# Micron NAND retry and command timing — deep research

**Question.** Close-out of `Q-002`'s Micron half: the command bytes the Rockchip
NAND controller sees, the access-time constants the loader pairs them with, the
Micron-specific retry handler (`0xEF` / `0x89`), and the 128-byte retry table that
the loader generates in RAM. No filesystem or firmware change is implied by
this document; it is a research artefact.

**Status.**

* Controller window + register access confirmed by two binaries (`E-165`, `E-173`).
* Controller-level command set + access-time table `VERIFIED` by scripted dispatch
  (`E-166`, `E-176`).
* The bytes are **controller codes**, not raw NAND opcodes (`E-167`).
* Micron handler located and disassembled (`E-168`, `E-176`), but whether this
  board takes it is `INFERRED`, not `VERIFIED`, because the fitted device id
  (`0x68`) is not in the static accept list (§7).

**Companions.** `research/unknown-aspects/MICRON-NAND-CONTROLLER.md`,
`research/kernel/LOADER-NAND-RECOVERY.md`, `research/rk29-reference/NAND-STORAGE.md`
(naming as filed), `research/EVIDENCE-INDEX.md` (entries `E-008b`, `E-146`,
`E-160`…`E-176`).

Source blobs: decrypted `rk29usbplug.dec.bin` (whole-blob RC4,
SHA-256 `4eb4e884…84884ce`, 56 204 B) and `FlashBoot.dec.bin`
(SHA-256 `02efef9d…22264c1`), from the OEM package's BOOT section.
Nothing is executed; `tools/kernel-recover/recover_loader.py` decrypts and an
ARM interpreter derives the dispatch table.

---

## 1. Controller register surface (what times talk to)

Controller base `0x10500000`, size `0x4000` (16 KiB); NANDC window confirmed by
the kernel resource list and by the loader's own literal at file `0x7884`
(`E-160`, `E-165`). The registers the driver actually touches (across both
blobs, 40 + 43 accesses) are exactly these:

| offset | field | role |
|---:|---|---|
| `+0x000` | chip-select / control word | bits [7:0] one-hot chip select (`1<<N`); bits [15:8] a *different* field preserved across low-byte writes; bit 12 chip-type flag; bits 5/9/13 hardware status |
| `+0x004` | FMWAIT / timing | `"AccessTime = %d ns, CycleTiming = %d ns FMWAIT @ 0x%x"` |
| `+0x008` | issue / trigger | set to `1` when a command is issued (also a multi-bit config on another path) |
| `+0x00C` | driver-composed flags word | bit 0, bit 4 (phase), bit 13, bit 18 among others; set/cleared *from* the command byte |
| `+0x010` | mode-3 parameter | bit 2 cleared |
| `+0x020` / `+0x0D0` | status pair | bit 0 = done, bit 4 = error |
| `+0x130` / `+0x150` | address latches | row/column packed as two 16-bit words |
| `+0x160` | retry/id field | bits 19:16 when bit 13 is set |

**Key correction (`E-173`).** `NANDC+0x00` is **not** "the command byte". The
command byte is kept in the *driver* structure (`chip->cmd` at struct `+0x12`);
the controller only ever sees the chip-select mask at `+0x000` and the flags
word at `+0x00C`. `0xFF` at `+0x000` (`0x6150`) is one leg of a
write-then-read-back handshake, not a NAND RESET.

---

## 2. Command bytes `0x00..0x3C`: mapping to access time and phase

These are the **controller's** command codes. `nand_write_cmd()` (`0x20F0`) stores
the byte into `chip->cmd` at structure offset `+0x12`, then composes the flags
word at `NANDC+0x00C`: bit 4 (phase) is **set** for `0x18`/`0x3C` and **cleared**
for `0x10`/`0x28`; `0x08` sets bit 13 (`0x2000`); `0x28`/`0x3C` set bit 18
(`0x40000`). Bit 4 for `0x00`/`0x08`/`0x0E` is **not explicitly modified**
and so inherits the register's previous value — treat as `UNKNOWN`.

The dispatch at file `0x273C..0x27C0` maps the saved command byte to an
access-time constant:

| controller command | role (as the loader uses it) | dispatch access time | type-2 variant (chip `status == 2`) | phase bit (`+0x00C` bit 4) | dispatch line |
|---:|---|---:|---:|---:|---:|
| `0x00` | not issued as a NAND command; default dispatch entry | **1028 ns** | 1028 ns | inherits | `0x2784` default |
| `0x08` | column read, flash type 2 | **1056 ns** | 1056 ns | (inherits / sets `0x2000`) | `0x2750` → `0x27A8` |
| `0x0E` | row address, flash type 2 | **1070 ns** | **1076 ns** | inherits | `0x2758` → `0x27B0`/`0x27BC` |
| `0x10` | column read, default flash type | **1056 ns** | 1056 ns | **cleared** | `0x2760` → `0x27A8` |
| `0x18` | row address, default flash type | **1070 ns** | **1076 ns** | **set** | `0x2744` → `0x27B0`/`0x27B8` |
| `0x28` | erase phase 1 | **1098 ns** | 1098 ns | **cleared** | `0x276C` → `0x2788` (`movw #0x44a`) |
| `0x3C` | erase phase 2 | **1133 ns** | 1133 ns | **set** | `0x2778` → `0x2788` (`movw #0x46d`) |

Read sequence (file `0x43B0..0x4430`): **row command first, then column
command**, with the `chip->status == 2` test picking the pair:

* type 2: row `0x0E` → column `0x08`
* type 3 (default): row `0x18` → column `0x10`

The address that follows is **not** written byte-by-byte: it is packed into the
two 16-bit latches at `+0x130` / `+0x150` (`word = flags | ((column & 0xff)
<< 1)`). Per `E-173` there is no byte-granular address store to the controller
in either blob.

**What is not in the map.** Every other byte in `0x00..0x3C` (and outside it)
falls through to the default branch (`movw r1, #0x404` = 1028 ns) in this
firmware. That is what the interpreter *derived* for this binary; it is not a
statement about what the controller would do if handed an arbitrary code.
The whole map above is controller-level (`E-167`): `0x00`/`0x10`/`0xFF`
coincide with standard NAND READ/PROGRAM/RESET, but `0x08`, `0x0E`, `0x18`,
`0x28`, `0x3C` are **not** NAND opcodes, and no translation table exists in
either blob, so the raw NAND command set stays `INFERRED`/`UNKNOWN`.

**The `0xFF` init path.** Init writes `0x00` to `+0x000`, reads it back and
expects `0`; then writes `0xFF`, reads back and expects `0xFF`; finally writes
`0x2000` as a capability probe (write, read, `tst r1, #0x2000` at `0x624C`).
Per `E-173` this is a register read-back handshake, not a RESET command.

---

## 3. Timing constants, loops and access parameters

### 3.1 Access-time range

The controller-level commands map into `1028..1133 ns` access time:

| command | ns |
|---:|---:|
| `0x00` (default) | 1028 |
| `0x08`, `0x10` | 1056 |
| `0x0E`, `0x18` | 1070 (type-2: 1076) |
| `0x28` | 1098 |
| `0x3C` | 1133 |

`FMWAIT` (`+0x004`) is programmed from `AccessTime`/`CycleTiming` with the
string `"AccessTime = %d ns, CycleTiming = %d ns FMWAIT @ 0x%x"`. The exact
value the driver computes for the fitted part's access time of 30 (loader probe
`E-146`) is **not recovered**: the driver reports it at run time and the
computation is not in the recovered calculation. Treat as `UNKNOWN` without the
UART probe.

### 3.2 Observed timing waits (uninterpreted)

| site | wait | context |
|---|---:|---|
| `0x58E0`, `0x5944` | `0xC8` = 200 | Micron handler, after mailbox write, before page read |
| `0x591C` | `0xC8` = 200 | Micron handler, after the row-issue call |
| `0x6FB0` | `0xC8` = 200 | vendor-dispatch primer, before each vendor id |

Hardware/units (clock cycles? microseconds?) are `UNKNOWN`. The only observable
is that the handler loops on these waits and retries when the read returns
`-1`.

### 3.3 Vendor dispatch primer (`0x6F4C`)

* Outer loop `r6 = 0..3`, bound `*(0x6FEC) == 4`.
* Inner loop over `[0x6000D91C] + 1` manufacturer ids.
* Permission gate for *this* branch: `*(gNandInfo + 0x0C) == 2` (chip type /
  flash type) — **not** the manufacturer. The Micron branch is entered on a
  *different* condition (manufacturer id `0x2C` at vendor index 4).
* `0x6F4C`'s constants are "observed but unexplained"
  (`MICRON-NAND-CONTROLLER.md` §2); they cannot be mapped to documented Micron
  registers from the file.

---

## 4. Micron retry handler (file `0x5868..0x59B4`)

Entry gate:

```
0x5880  ldrb  r0, [r4, #0x14]      ; vendor enum (r4 = gNandInfo = 0x60020D0C)
0x5884  cmp   r0, #4
0x5888  bne   0x59AC                 ; Micron = index 4 only
```

The vendors table (`0xD948`): `EC 98 AD C1 2C 07 20 89 45` → index 4 is
`0x2C = Micron`. The Micron routine inherits the caller's **flash type**
(`chip->status`) — it never decides the `0x0E`/`0x08` vs `0x18`/`0x10` pair
itself (§2).

Mailbox writes (into the driver structure, never into a controller register):

```
0x58D4  str   sb, [r4, #0x08]     ; 0xEF   (opcode mailbox)
0x58D8  str   sl, [r4, #0x04]     ; 0x89   (column mailbox)
```

`0xEF` and `0x89` are controller-command *mailboxes*: opcodes the driver records
in `gNandInfo +0x04/+0x08` that the Rockchip NANDC uses to reach the Micron
part. They are **not** raw NAND opcodes (Micron READ/PROGRAM/ERASE are
`0x00`/`0x80`/`0x8A`/`0x60`/…), and they are **not** writes to `NANDC+0x00`.
What they map to at the NAND is `UNKNOWN` (no translation table exists).

Attempt flow (static read):

1. `0x5890` clears `*(r4+0x81)` and `*(r4+0x84)` (strh).
2. argument plumbing (`0x2CF0`, `0x24E4`, `0x7188`).
3. `r5 = 0`; `fp = -1` (failure sentinel); `sb = 0xEF`; `sl = 0x89`.
4. loop at `0x58CC`:
   * `0x58D0` `bl 0x21E4` (address setup, role `UNKNOWN`),
   * write mailboxes `0xEF`/`0x89`,
   * `0x58E0` `bl 0x7170` wait 200,
   * `*(r4+0x00)` receives `r5+1`, then is zeroed (×3),
   * `0x58FC` `bl 0x2264` page read,
   * `0x590C` `bl 0x378C` (issue/read, role `UNKNOWN`),
   * `r6 = result`,
   * `0x5920` if `r6 != -1` leave the loop,
   * `r5++`; continue while `r5 < 7` (`cmp r5, #7` / `blo 0x58CC`).
5. Finalising block at `0x5934`: address setup again, mailbox writes again,
   wait 200, `*(r4+0x00)` zeroed (×4).
6. At `0x595C`: if `r5 >= 2`, read `*(r8+0x0A)` and skip if `r6 < (that >> 1)`.
7. At `0x596C`: if `r6 != -1`, `bl 0x253C` (unknown correction).
8. At `0x5978`: on final failure (`r6 == -1`) increment `*(0x6000D91C + 4)` and
   print `"Micron row=%lx,count %ld,status=%d"` (`pc`-relative add at `0x599C`
   lands at file `0x5B74`), then the vendor line.
9. Cleanup and `return r6`.

**Attempt count discrepancy.** Static reading says the body runs for `r5 = 0..6`
→ **7 attempts**. `E-176` states "up to 8 attempts". Either the evidence counts the
terminating/finalising attempt differently, or one of the two figures is off by
one. **Which holds on the board is `UNKNOWN` until the UART prints it or the
loop is re-traced.**

---

## 5. The read-retry table: 128 bytes, generated at run time

There is **no** Micron retry table in flash. The only file-backed retry tables
are Hynix at `0xDA64` and Samsung at `0xDA80`. What Micron uses is built into
RAM by `0x51E0..0x5414`.

### 5.1 Location and entry

* Table base = `gNandInfo - 0x80` = `0x60020D0C - 0x80` = **`0x60020C8C`**.
* Size **0x80 = 128 bytes**.
* Generator entry `0x51E0`.

Entry sequence:

```
0x51E0  r0 = *(u32*)0x10101FF0
0x51E8  r0 = *r0
0x51F8  if r0 == 0x32383158 -> 0x5204   ; 'X182' as u32 little-endian
0x51FC  r1 = 0x60020D0C (gNandInfo)
0x5200  r4 = r1 - 0x80                     ; retry table base
0x5204  r0 = 0
0x520C  strb r0, [r4, r0]                 ; zero the whole 128 B
... until r0 >= 0x80
```

So when `*(u32*)0x10101FF0 == 0x32383158`, the table is **all zero**. That
runtime gate is observed but its meaning and its value on this board are
`UNKNOWN` (`MICRON-NAND-CONTROLLER.md` §4).

### 5.2 Device gating before generation (`0x51E0..0x53E8`)

Generation proceeds only under layered gates:

1. Runtime gate above; if it fires → zero table, done.
2. If `flash type ∈ {0, 1}` (`*(gNandInfo+0x0C)`) → zero fill again.
3. Otherwise if `flash type == 4` → enter the Micron-device branch at
   `0x5328`; else fall to other branches:
   * `0x52C4..0x52F4`: `r0` if `r0 <= 3`, else `2*r0 - (3 if odd else 2)`
     → `00 01 02 03 06 07 0A 0B 0E 0F …`
   * `0x5304..0x5328`: `r0` if `r0 <= 1`, else `2*r0 - 1`
     → `00 01 03 05 07 09 0B 0D 0F …`
   * `0x53EC..0x5410`: `r0` if `r0 <= 1`, else `3*r0 - 3`
     → `00 01 03 06 09 0C 0F 12 15 …`
4. In the Micron branch, the device id is read through a pointer initialised at
   `0x6F78` (`0x6002180C`), loading four consecutive bytes. Only these are
   accepted:

| `(+1)` | `(+2)` | `(+3)` | `(+4)` | extra condition |
|---:|---:|---:|---:|---|
| `0x64` | `0x44` | `0x4B` | `0xA9` | none |
| `0x84` | `0xC5` | `0x4B` | `0xA9` | none |
| `0x88` | `0x24` | `0x4B` | `0xA9` | requires `*(0x6002180C + 5) == 0x84` |

If the device is accepted, the table is produced by `0x53AC..0x53E8`:

```
0x53AC  r0 = 0
0x53B0  b       0x53D0
0x53B4  if r0 > 5:
            tst r0, #1                      ; odd/even
            odd   -> r1 = 5
            even  -> r1 = 4
            r1 = 2*r0 - r1                 ; rsb
        else:
            r1 = r0
0x53D0  *(r4 + r0) = r1 & 0xff
0x53D8  r0 = (r0 + 1) & 0xff
0x53E0  if r0 < 0x80:  b 0x53B4
```

Result — the 128-byte Micron table `E-176` quotes:

```
00 01 02 03 04 05 08 09 0C 0D 10 11 14 15 18 19
1C 1D 20 21 24 25 28 29 2C 2D 30 31 34 35 38 39
3C 3D 40 41 44 45 48 49 4C 4D 50 51 54 55 58 59
5C 5D 60 61 64 65 68 69 6C 6D 70 71 74 75 78 79
7C 7D 80 81 84 85 88 89 8C 8D 90 91 94 95 98 99
9C 9D A0 A1 A4 A5 A8 A9 AC AD B0 B1 B4 B5 B8 B9
BC BD C0 C1 C4 C5 C8 C9 CC CD D0 D1 D4 D5 D8 D9
DC DD E0 E1 E4 E5 E8 E9 EC ED F0 F1 F4 F5 F8 F9
```

I.e. positions `0..5` are identity; for every `r0 >= 6` the stored byte is
`2*r0 - (5 if odd else 4)`. Positions 6 and 7 give `8, 9`; the pattern is a
byte-pair walk with a 4-unit step.

---

## 6. Assumptions for the 128-byte table (explicit)

1. **Generation, not storage.** The table is assumed RAM-resident and
   generated by `0x51E0..0x5414`; there is no file-backed Micron table to read
   (`Hynix 0xDA64`, `Samsung 0xDA80` are the only file-backed ones). If a future
   blob shows a third file-backed Micron table, this conclusion is wrong. Confidence:
   `VERIFIED` for the generator, `INFERRED` for its coverage of all Micron cases.
2. **Base and size.** `r4 = gNandInfo - 0x80` with `gNandInfo = 0x60020D0C`,
   therefore base `0x60020C8C`, 128 bytes. Assumption: `gNandInfo` does not move
   between loader versions; if it did, the base moves with it. Confidence: `VERIFIED`
   in this blob.
3. **Bounds.** The generator loops `r0 = 0..0x7F` with `r0 = (r0+1)&0xff` and
   stops at `r0 >= 0x80`. No index beyond 127 is written; 128 is the whole table.
   Confidence: `VERIFIED`.
4. **Runtime gate semantics.** The meaning of `*(u32*)0x10101FF0 == 0x32383158`
   and which branch the fitted board takes are `UNKNOWN`. If the gate fires, the
   *whole* retry path uses a zero table regardless of device branching.
5. **Device id match.** The Micron generation branch requires ids
   `{0x64, 0x84, 0x88}` (with compound case requiring
   `*(0x6002180C + 5) == 0x84`). The fitted id is `0x68` (`E-146`), which is in
   **none** of these tables. Therefore the assertion that this board uses the
   generated 128-byte table above is an **inference**, not a fact (§7).
6. **Formula scope.** The `2*r0 - (4|5)` formula is the *output* of one generator
   branch. It is not established that no other Micron variant loads a different
   formula (`0x52C4`, `0x5304`, `0x53EC` branches) or a file-backed table.
7. **Semantic meaning of table bytes.** The stored bytes are retry indices fed to
   the Micron controller. Their mapping to NAND-level retry parameters
   (voltage shift, read level, etc.) is not decoded here and cannot be, without
   controller documentation. Confidence: `UNKNOWN`.
8. **`pSpec->pReadRetrial` is not a pointer.** It is the byte at
   `gNandInfo + 0x50`, observed as a small value (e.g. `2`). Printed by the
   `"randomizer = %x … pSpec->pReadRetrial = %x eccbit=%d"` line.
9. **"randomizer"** is a big-endian u32 inside the spec structure, not a
   controller register. Do not treat it as MMIO.
10. **Attempt count.** Either 7 (static, `r5 = 0..6`) or 8 (as paraphrased by
    `E-176`) depending on how the finalising block is counted. Not resolved.

---

## 7. The board caveat: device id `0x68` vs the static tables

The fitted flash reports `2c 68 04 4a a9` (Micron, 4 GB, 4 KB page, 1 MB block,
24-bit ECC — *corrected 2026-11-08 to **18-bit** by the live kernel, `E-187`* — `E-146`). Manufacturer byte `0x2C` selects the Micron vendor
branch (index 4), so the part is Micron. But the retry generator's id gate
accepts only `0x64 / 0x84 / 0x88` and the fitted id is `0x68`.

Therefore only these statements are defensible:

* the part is a Micron MLC NAND, `VERIFIED` (teardown marking + probe);
* the Micron handler *as coded* writes `0xEF`/`0x89`, waits `0xC8`, reads, and
  retries up to the bound, `VERIFIED` against this blob;
* whether this board actually runs that handler, uses the generated 128-byte table,
  and uses the `0xEF`/`0x89` mailbox path is `INFERRED`, not `VERIFIED`;
* if `0x68` is rejected by `0x534C/0x5358/0x5360`, the board falls through to
  one of the other formulas in §5.2 (or to a zero table), and the table bytes in
  §5 apply to one of the accepted ids, **not necessarily** to this device.

The closing evidence is the loader's own report line
`"No.%d FLASH INFO:%x %x %x %x %x %x"` (file `0x599C`-adjacent print site),
which would say which id the loader detected and which branch it selected. That
requires the UART console (`E-091`) and is the open hardware item (§8).

---

## 8. What stays open

1. **Which command pair the fitted part uses.** `chip->status == 2` →
   `{0x0E, 0x08}` vs default → `{0x18, 0x10}`. The Micron path inherits it
   rather than deciding it (`E-167`, `E-168`).
2. **Raw NAND command set.** The bytes above are controller codes; no
   controller documentation shipped in the repo, and none appears in either blob.
3. **`+0x000` [15:8] field and bits 9/13.** Set by the controller/driver but
   their meaning beyond chip-type flag is not decoded (`E-173`).
4. **Units of the `0xC8 = 200` waits.** `UNKNOWN`.
5. **`0x6F4C`'s primer constants** and the unknown functions called by the
   Micron handler (`0x21E4`, `0x2264`, `0x24E4`, `0x253C`, `0x2CF0`, `0x378C`,
   `0x7170`, `0x7188`, `0x72D4`).
6. **The run-time gate value** at `0x10101FF0` and whether it is
   `0x32383158` on this board.
7. **Run-time confirmation**: boot the device on its UART console, capture the
   `FLASH INFO`/`Micron row=…` line, and compare the reported id against the id
   gate in §5.2.

---

## 9. Reproducing any fact here

Decrypt (whole-blob for `rk29usbplug`, per-512 for `FlashBoot` / `FlashData`)
without executing firmware:

```sh
python3 tools/kernel-recover/recover_loader.py \
    research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img \
    /tmp/loader-out
```

The loader tool validates its input by counting *recognisable Rockchip SDK
strings* (8 on `rk29usbplug`, 11 on `FlashBoot`) and fails loudly on the wrong
variant; it derives the command → access-time table with a hand-written ARM
interpreter and fails if the decoded dispatch disagrees with the quoted table.
Set `RECOVER_LOADER_TRACE=1` to watch it.

Keep kernel crates dependency-free: no change to repository source is made by
this document.
