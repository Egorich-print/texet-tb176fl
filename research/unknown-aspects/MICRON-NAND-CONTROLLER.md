# Micron NAND controller — loader-side vendor path

**Question.** `Q-002` tail: the **Micron** vendor path in the NAND driver
that the factory *kernel* cannot be shown to reach — who picks it, what
`0xEF` and `0x89` are, and whether the read-retry table exists in the
firmware or is built at run time.

**Answer.** The branch is selected at file offset `0x6F4C`… from a nine-byte
vendor-id table at file `0xD948`; file `0x5868` is the Micron handler; it
writes **`0xEF`** into mailbox field `+8` and **`0x89`** into mailbox field `+4`
of the driver structure `0x60020D0C`; the retry table is **generated**, not
file-backed. All offsets below are file offsets in the *decrypted* blob
`rk29usbplug.dec.bin` unless labelled `VA`. Unresolved items are listed in
§8 and marked `UNKNOWN`.

**Status.** `VERIFIED` for the disassembly facts quoted here; `INFERRED` for
whether the *fitted* board takes them. Source of truth for the *board*: the
loader's live report (Flash ID `2c 68 04 4a a9`, 4 GB, 4 KB pages,
1 MB blocks, 24-bit ECC (*corrected 2026-11-08 to **18-bit** by the live kernel, `E-187`*), `E-146`).

---

## 0. Inputs

| input | how it is produced |
|---|---|
| `research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img` | supplied OEM package |
| `rk29usbplug.dec.bin` (56204 B) | `python3 tools/kernel-recover/recover_loader.py <img> /tmp/loader-out` — whole-blob RC4, validated on all 8 anchors |
| `System.map` (28604 symbols) | `python3 tools/kernel-recover/recover_factory_kernel.py <img> /tmp/recover_factory` |
| `research/.../LOADER-NAND-RECOVERY.md` | command/bits pass (`E-166`, `E-173`) |

Reproduce (decrypts only, never executes firmware):

```sh
python3 tools/kernel-recover/recover_loader.py \
    research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img \
    /tmp/loader-out
```

The blob is not committed; its SHA-256 is
`4eb4e884ca4d9aceaa25fdf77a169e96d6887444d3c5793eff4d63cdc84884ce`
(`LOADER-NAND-RECOVERY.md` §1.2).

---

## 1. Kernel-side anchors (`System.map`)

The factory kernel does not export the low-level chip driver; what it exports
is the thin MTD shim and the printed version. The relevant symbols:

| VA | symbol | fact read from the image |
|---|---|---|
| `0xC0418CA8` | `rknand_init` | driver init |
| `0xC0447FD0` | `rk29_nand_io_init` | the IO pin setup, pins named by the kernel (`flashdata8..15`, `flashcsn1..6`, `flashcs7_mddrtq`, `flashdqs`) |
| `0xC05EBCBC` | `rknand_read` | wrapper over the function-pointer table |
| `0xC05EBD04` | `rknand_write` | wrapper over the function-pointer table |
| `0xC05EBD60` | `rknand_erase` | wrapper over the function-pointer table |
| `0xC05EBF94` | `rknand_probe` | probe/geometry match |
| `0xC07E0818` | `rknand_base_version` | the literal `rknand_base.c version: 4.40 20120824` |
| `0xC05A0FD0` | `epd_lut_from_nand_init` | the only kernel caller that fetches a waveform from NAND |
| `0xC08A58B8` | `__ksymtab_nand_manuf_ids` | the exported ksymtab for the manufacturer list (the unexported table is not reachable by name) |

The controller window is `0x10500000..0x10503FFF` and is declared by the
kernel's own unnamed `IORESOURCE_MEM` entry (`E-160`). The driver that prints
`rknand_base.c version: 4.40 20120824` is the one this book runs.

The kernel identifies the part by **manufacturer id + device id** against its own
tables (`nand-chip-table.tsv` / `nand-manuf-table.tsv`, 44 + 10 entries,
`FACTORY-KERNEL-RECOVERY.md` §4.3). The manufacturer table carries
`0x2C = Micron`, and the Micron *device* ids in it are
`0xDA, 0xA2, 0xA1, 0xAA, 0xAC, 0xA3, 0xA5`. **`0xEC` Samsung and
`0x98` Toshiba do not** take this path: they have their own retry tables
below.

---

## 2. Vendor branch selection in the loader

The loader's vendor table is nine bytes, at file `0xD948`:

```
0xD948:  EC 98 AD C1 2C 07 20 89 45
```

Index in this table is the branch id the rest of the driver uses:

| index | manufacturer byte | vendor |
|---:|---:|---|
| 0 | `0xEC` | Samsung |
| 1 | `0x98` | Toshiba |
| 2 | `0xAD` | Hynix |
| 3 | `0xC1` | unknown (no string) |
| **4** | **`0x2C`** | **Micron** |
| 5 | `0x07` | Renesas |
| 6 | `0x20` | ST Micro |
| 7 | `0x89` | unknown |
| 8 | `0x45` | unknown |

`0x2C = Micron` is at index **4**, and the Micron handler at `0x5868` is
entered only when the selected vendor enum is `4`:

```
0x5880  ldrb  r0, [r4, #0x14]    ; vendor enum
0x5884  cmp   r0, #4
0x5888  bne   #0x59ac             ; not Micron: return
```

Where `r4 = 0x60020D0C` (`gNandInfo`) and `r4 + 0x14` is the selected
manufacturer. The static dispatch (`0x6F4C`) that primes vendor parameters
also requires a different condition — `*(r4 + 0x0C) == 2` (chip-type/flash
type) — before it walks the table. **What index 3 / 7 / 8 name is not
recorded anywhere in the strings; those branches are `UNKNOWN`.**

The dispatch at `0x6F4C` loops `r6 = 0..3` outer and an inner loop of
`[0x6000D91C]+1` ids, priming `gNandInfo` fields. Its constants cannot be
mapped to documented Micron registers without vendor data; **treat `0x6F4C`
as observed but unexplained**.

---

## 3. What `0xEF` and `0x89` are (the "mailbox")

In `0x5868`, immediately after selecting the part, the handler loads
two constants into registers named for their purpose in the source:

```
0x58C4  mvn   fp, #0               ; -1 (failure sentinel)
0x58C8  mov   sb, #0xEF             ; stored at r4 + 0x08
0x58CC  mov   sl, #0x89             ; stored at r4 + 0x04
```

and every iteration it writes them into the **driver's** structure, not into a
controller register:

```
0x58D4  str   sb, [r4, #0x08]     ; 0xEF   (opcode mailbox)
0x58D8  str   sl, [r4, #0x04]     ; 0x89   (column mailbox)
```

The handler then waits `0xC8` (200) via the routine at `0x7170`,
zeroes `*(r4 + 0x00)` three times, calls the page reader at `0x2264`,
and issues the row through `0x378C`. It repeats this while the read returns
`-1` (`0x5920 cmp r6, #-1` → `bne`).

**`0xEF` and `0x89` are therefore controller-command *mailboxes* inside the
driver: opcodes the driver records in `gNandInfo + 0x04/+0x08` that the
Rockchip NANDC uses to reach the Micron part.** They are **not** raw NAND
opcodes (the standard Micron READ/PROGRAM/ERASE bytes are `0x00`/`0x80`/
`0x8A`/`0x60`/…), and they are **not** writes to `NANDC + 0x00`. The public
RK29 SDK has no table mapping these to a NAND command; the controller generates
the NAND-level sequence internally (`E-167`). *What `0xEF`/`0x89` map to at
the NAND is `UNKNOWN`.*

The full handler (file `0x5868`…`0x59B4`), with the two mailbox writes marked:

```
0x5868  push  {r0-r3,r4-r7,r8,sb,sl,fp,lr}
0x5870  r4 = *(pool@0x4EDC) = 0x60020D0C   (gNandInfo)
0x5880  if *(r4+0x14) != 4 -> 0x59AC            ; Micron only
0x5888  bl    0x72D4
0x5890  *(r4+0x81) = 0
0x5898  *(r4+0x84) = 0  (strh)
0x589C  ... argument plumbing (0x2CF0, 0x24E4, 0x7188)
0x58BC  r5 = 0 ; fp = -1 ; sb = 0xEF ; sl = 0x89
0x58CC ---- attempt loop ----
0x58CC  r0 = *(sp+4)
0x58D0  bl    0x21E4           ; address setup (?)
0x58D4  *(r4+0x08) = sb   (0xEF)      ; opcode mailbox
0x58D8  *(r4+0x04) = sl   (0x89)      ; column mailbox
0x58DC  r0 = 0xC8
0x58E0  bl    0x7170           ; wait 200 (units UNKNOWN)
0x58E4  *(r4+0x00) = r5+1
0x58EC  *(r4+0x00) = 0  (x3)
0x58F8  r0 = *(sp+4)
0x58FC  bl    0x2264           ; page read
0x5904  *(sp+0x00) = fp       ; -1
0x5908  ldm   r6, {r0-r3}
0x590C  bl    0x378C           ; issue/read (?)
0x5910  r6 = r0                ; result
0x5914  r0 = *(sp+0x0C)
0x5918  r1 = 0
0x591C  bl    0x2CF0
0x5920  if r6 != -1 -> 0x5934  ; success, leave loop
0x5928  r5++
0x592C  cmp   r5, #7
0x5930  blo   0x58CC           ; retry while r5 < 7  (see note on count)
0x5934  r0 = *(sp+4)
0x5938  bl    0x21E4           ; (re)address setup
0x593C  *(r4+0x08) = 0xEF
0x5940  *(r4+0x04) = 0x89
0x5944  r0 = 0xC8
0x5948  bl    0x7170
0x594C  *(r4+0x00) = 0 (x4)
0x595C  if r5 >= 2 -> read *(r8+0x0A); and if r6 < (that>>1) -> skip
0x596C  if r6 != -1 -> bl 0x253C (unknown correction, skipped on final failure)
0x5978  if r6 == -1  -> 0x598C..0x59A8
0x5980  *(0x6000D91C + 4)++    ; error counter
...
0x599C  print "Micron row=%lx,count %ld,status=%d"  (r1=row, r2=tries, r3=r6)
0x59A4  print (vendor line)
0x59AC  cleanup; return r6
```

**Attempt count.** The bound is literally `cmp r5, #7` / `blo 0x58CC`, and `r5`
starts at `0`, so the body runs for `r5 = 0..6` — **7 attempts** by a static
read. `E-176` states "up to **8** attempts"; either that figure counts the
terminating status differently or it is off by one. **Which is correct on the
board is `UNKNOWN` until the loop is traced or the device prints it.**

On final failure the handler increments the word at `0x6000D91C + 4` and prints

```
"Micron row=%lx,count %ld,status=%d"
```

at file `0x5B74` (the `pc`-relative add at `0x599C` lands on it).

The functions `0x21E4`, `0x2264`, `0x24E4`, `0x253C`, `0x2CF0`, `0x378C`,
`0x7170`, `0x7188`, `0x72D4` are called but their strings/operational role
are **not** recovered in this pass → `UNKNOWN`.

---

## 4. Retry table generation (run-time, not file-backed)

There is **no** Micron retry table in the flash image. The only file-backed
tables are Hynix at `0xDA64` and Samsung at `0xDA80`. What Micron uses is
built into RAM at **`gNandInfo - 0x80`** (`0x60020C8C`) by the routine at
file `0x51E0` (`0x51E0..0x5414`).

Entry (`0x51E0`):

```
0x51E0  r0 = *(u32*)0x10101FF0      ; runtime value in the ROM-mapped FlashData region
0x51E8  r0 = *r0
0x51F8  if r0 == 0x32383158 -> 0x5204  ; 'X182' bytes
0x51FC  r1 = 0x60020D0C (gNandInfo)
0x5200  r4 = r1 - 0x80              ; the retry table base
0x5204  r0 = 0                       ; zero the 128-byte table
0x520C  strb r0, [r4, r0]
0x5210..0x521C r0 = (r0+1)&0xff ; until r0 >= 0x80 (128 bytes)
```

So when `*(u32*)0x10101FF0 == 0x32383158`, Micron (and any other branch that
reaches this) uses a **zero retry table**. That runtime gate is observed but
its meaning and its value on this board are `UNKNOWN`.

If the gate is not satisfied, the routine falls through into the vendor-specific
branches at `0x5228..0x5414`, using `[gNandInfo + 0x0C]` (flash type):

- if `*(gNandInfo + 0x0C) == 0` or `1` — zero fill again
- if `== 4` — enters the Micron-device branch below; otherwise falls through
  to `0x532C`, `0x53EC` etc.

The Micron device branch (`0x5328..0x53E8`) requires
`*(gNandInfo + 0x0C) == 4` and then a **second** gate on the device id read
out of the part. That id comes via a pointer initialised at `0x6F78`:
`0x6002180C`; the routine loads four consecutive bytes and accepts only these:

| `*(+1)` | `*(+2)` | `*(+3)` | `*(+4)` | additionally |
|---:|---:|---:|---:|---|
| `0x64` | `0x44` | `0x4B` | `0xA9` | (none) |
| `0x84` | `0xC5` | `0x4B` | `0xA9` | (none) |
| `0x88` | `0x24` | `0x4B` | `0xA9` | requires `*(0x6002180C + 5) == 0x84` |

If the device is accepted, the table is generated by the loop at
`0x53AC..0x53E8`:

```
0x53AC  r0 = 0
0x53B0  b       0x53D0
0x53B4  if r0 > 5:
            tst r0, #1
            if odd:   r1 = 5
            if even:  r1 = 4
            r1 = 2*r0 - r1          (rsb)
          else:
            r1 = r0
0x53D0  *(r4 + r0) = r1 & 0xff
0x53D8  r0 = (r0 + 1) & 0xff
0x53E0  if r0 < 0x80:  b 0x53B4
0x53E8  (exit)
```

That yields the 128-byte pattern that `E-176` quotes:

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

(i.e. bytes 0..5 are identity, then every `r0 >= 6` is mapped to
`2*r0 - (5 if odd else 4)`.)

Other generation formulas present in the same routine:

| range | formula | first bytes |
|---|---|---|
| `0x52C4..0x52F4` | `r0` if `r0 <= 3`, else `2*r0 - (3 if odd else 2)` | `00 01 02 03 06 07 0A 0B 0E 0F …` |
| `0x5304..0x5328` | `r0` if `r0 <= 1`, else `2*r0 - 1` | `00 01 03 05 07 09 0B 0D 0F …` |
| `0x53EC..0x5410` | `r0` if `r0 <= 1`, else `3*r0 - 3` | `00 01 03 06 09 0C 0F 12 15 …` |

**Which of the four formulas a given chip receives is never recorded by a
printed string.**

The printed pointer `pSpec->pReadRetrial = %x` is **not a pointer**: it is
the byte at `gNandInfo + 0x50`; on this code path it is small (e.g. `2`).
`"randomizer = %x"` is a **big-endian u32 in the spec structure**, not a
controller register.

---

## 5. Timing loops and access-time constants

The controller-level command dispatch is at file `0x273C..0x27C0`. It loads the
saved command byte from `(chip structure) + 0x12` and selects a constant:

| command | access time | compared at |
|---:|---:|---:|
| `0x00` | 1028 ns | default branch |
| `0x08` | 1056 ns | `0x2750` |
| `0x0E` | 1070 ns (1076 for type-2) | `0x2758` |
| `0x10` | 1056 ns | `0x2760` |
| `0x18` | 1070 ns (1076 for type-2) | `0x2744` |
| `0x28` | 1098 ns | `0x276C` |
| `0x3C` | 1133 ns | `0x2778` |

The page read issues **row command then column command** (`0x18`/`0x0E` then
`0x10`/`0x08`), and the flash type (the `chip->status == 2` test at
`0x43B8`) decides which pair is used. **The Micron routine at `0x5868`
inherits the caller's type rather than deciding it.**

The control regs and handshake are as in `LOADER-NAND-RECOVERY.md` §4: base
`+0x000` is a **chip-select/control** word (not a command byte), `+0x00C` is
the flags word, bit 4 of which is the phase bit (set for `0x18`/`0x3C`,
cleared for `0x10`/`0x28`); `0xFF` written there is a
**write-then-read-back handshake**, not a RESET.

Timing loops that are observable but uninterpreted:

- `0x58E0` / `0x5944` / `0x591C` waits `0xC8` = 200 (`bl 0x7170`) — units
  and hardware are `UNKNOWN`.
- `0x6FB0` waits the same `0xC8` before priming each vendor id.
- The outer vendor loop `0x6F4C` runs four iterations (`r6` 0..3) with a
  `0x6FEC == 4` bound and an inner loop of `[0x6000D91C]+1` ids.

---

## 6. Note on this board (the one number that does not fit)

The live report (`E-146`) says the fitted flash id is **`2c 68 04 4a a9`** —
manufacturer `0x2C` (Micron, in the kernel's table too), **device id `0x68`**.

But the Micron table generator above gates on
`device id ∈ { 0x64 , 0x84 , 0x88 }` at `0x534C`/`0x5358`/`0x5360`.
**`0x68` is in none of those static tables.** Therefore the only statement
that can be made about the fitted part is:

- it is a Micron part (manufacturer byte `0x2C`), and
- **whether it takes the Micron-specific `0xEF`/`0x89` path, the generated
  128-byte retry table, and the `0xC8`-wait handling is an inference, not a
  fact.**

The loader's report line

```
"No.%d FLASH INFO:%x %x %x %x %x %x"
```

would settle which id the loader detected; capturing it requires the UART
console (`E-091`) and is the open hardware item.

---

## 7. Exact references for reproducibility

| item | location |
|---|---|
| vendor table | file `0x0D948`: `EC 98 AD C1 2C 07 20 89 45` |
| enum gate (Micron = 4) | file `0x05880` |
| mailbox writes | file `0x058D4` (`0xEF` → `+8`), `0x058D8` (`0x89` → `+4`) |
| print on failure | file `0x0599C` (string `0x05B74`) |
| retry handler | file `0x05868..0x059B4` |
| generator entry | file `0x051E0` |
| runtime gate | `*(u32*)0x10101FF0 == 0x32383158` |
| generation loop | file `0x053AC..0x053E8` |
| bonded part ids | file `0x0534C / 0x05358 / 0x05360` |
| Hynix table | file `0x0DA64` |
| Samsung table | file `0x0DA80` |
| access-time dispatch | file `0x0273C..0x027C0` |
| driver structure / mailbox base | file pool at `0x04EDC` = `0x60020D0C` |
| kernel NAND window | `0x10500000..0x10503FFF` (`rknand_base_version` VA `0xC07E0818`) |
| kernel entry points | `rknand_read` VA `0xC05EBCBC`, `rknand_write` `0xC05EBD04`, `rknand_erase` `0xC05EBD60` |

---

## 8. What is `UNKNOWN`

- Which manufacturer branch indices 3 / 7 / 8 name, and what those paths do.
- The role of `0x6F4C`'s priming loop and its constants.
- The purpose and units of the `0xC8` (200) wait routine `0x7170`.
- The meaning of the runtime word `*(u32*)0x10101FF0` and of the
  `0x32383158` comparison.
- The identities of `0x21E4`, `0x2264`, `0x24E4`, `0x253C`, `0x2CF0`,
  `0x378C`, `0x7188`, `0x72D4`.
- Whether the fitted part (device id `0x68`) selects the Micron-specific
  `0xEF`/`0x89` path or one of the generic formulas.
- The NAND-level translation of `0xEF`/`0x89`.
- The true attempt count (static read says 7; `E-176` says 8).
- Whether the raw command set the controller generates matches standard Micron
  opcodes.
- Any of this being asserted as verified hardware behaviour: **all of it is
  static analysis of a decrypted loader; none has been run on the board.**
