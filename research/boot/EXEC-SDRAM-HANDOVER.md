# What the loader does with `rkflashtool B`'s two addresses (2026-11-09)

**Question.** `rkflashtool` v6.1's verb

```
rkflashtool B krnl_addr parm_addr     exec SDRAM
```

sends `send_exec(offset - SDRAM_BASE_ADDRESS, size - SDRAM_BASE_ADDRESS)`
(`rkflashtool.c:545`, `SDRAM_BASE_ADDRESS = 0x60000000`, `rkflashtool.h:9`), i.e. two
**absolute** addresses with the SDRAM base subtracted on the host side. `E-217`
fixes the host side. What is missing is the **device side**: which handler
implements `RKFT_CMD_EXECUTESDRAM` (`0x00000a19`), and what it does with
address #1 (the "kernel" address) and address #2 (the "parm" address).

**Answer.** **The USB loader this board's RKFW carries — `rk29usbplug`, the
binary `rkflashtool L` loads — does not implement `0xa18`/`0xa19` at all.** Its
RKFT dispatcher recognises exactly fourteen command sub-codes (`0x00`–`0x06`,
`0x0b`, `0x0c`, `0x1a`, `0x1b`, `0x21`, `0x22`, `0xff`); `0x17`, `0x18` and `0x19`
fall into its "unknown command" error path. **`rkflashtool M` and `rkflashtool B`
therefore cannot work against the USB loader.**

The **factory bootloader** `FlashBoot` does implement them, and it answers the
question:

* `0xa18` (**WRITESDRAM**) — the loader takes the address from the command's
  `offset` field, **adds `0x60000000` back**, and DMAs the host's bulk-OUT
  payload there; it then zero-fills `0x200` bytes past the payload. The wire
  address is therefore **relative to the SDRAM base** — the exact inverse of
  `rkflashtool`'s host-side subtraction.
* `0xa19` (**EXECUTESDRAM**) — the loader takes **two** addresses, converts
  **both** from relative to absolute by adding `0x60000000`, and parks them in
  the USB state struct:
  * one from the command's own `offset` field (`cmd[17..20]`) → `state[0xc]`;
  * one from a **fixed RAM word at `0x6009ab96`**, read as a **big-endian u32**
    → `state[8]`.

  The `EXECUTESDRAM` arm **never reads `cmd[22..25]` as an address** — i.e. it
  ignores `rkflashtool`'s *second* argument (`parm_addr`).

**Neither the `EXECUTESDRAM` arm nor the USB receive path parses a Rockchip
parameter block.** The tag parser (`MAGIC:`, `ATAG:`, `KERNEL_IMG:`, …) lives at
file `0x15f20` and is reached only from the flash-boot path (file `0x166c0`).
So the answer to "is address #2 a `PARM` block the loader parses, or the ATAG
pointer it hands to the kernel?" is: **neither — address #2 is not a parameter
block at all.** It is a plain RAM address, read from a fixed location, and the
loader adds the SDRAM base to it exactly as it does to address #1.

**Status: the two addresses are located and their arithmetic is settled; which
of the two is the kernel entry and which is the ATAG pointer is not.** The
consumer of `state[8]` / `state[0xc]` was not located (§6, rows 13–15).

---

## 1. Method

No hardware was touched: no `adb`, no `rkflashtool`, no UART, no USB
enumeration. Everything below is a static read of the decrypted blobs already
in `/tmp/loader-out/` (`rk29usbplug.dec.bin`, SHA-256 `4eb4e884…84ce`;
`FlashBoot.dec.bin`, SHA-256 `02efef9d…64c1`) and of the `rkflashtool` 6.1
sources in `/tmp/rkflashtool-6.1-src/`.

Scratch tooling (all under `/tmp/exec-sdram/`, nothing written into the repo):

| script | what it does |
|---|---|
| **`dispatch.py`** | **a mini ARM interpreter that executes only the RKFT dispatch function of each blob and prints, for every possible command sub-code, the handler it reaches.** ARM's rule is applied literally: reading `PC` yields *instruction address + 8*. This removes the hand-derivation risk in the `ADDLO PC, PC, R0, LSL #2` jump tables. |
| `branches.py` | enumerates every `b*`/`bl*` with an immediate target — used to prove "only caller" claims |
| `ldrefs.py` / `pcadd.py` | every PC-relative literal load / `add rX, pc, #imm` with its pool address and value |
| `armdis.py` / `sweep.py` | capstone wrapper; whole-blob linear sweep with `skipdata` |
| `calls.py`, `structrefs.py` | call-graph helper; accesses to a RAM struct reached through a literal pool slot |

Two helpers turned up and are used below: `0x19a34` / `0x19a54` (Thumb-2 stubs)
are `get_le32` / `put_le32`; `0x15a00` (`b 0x1a6c8`) is a **D-cache clean** for
`[buffer, buffer+len)` (CP15 `c7/c14`), not a USB read — the USB DMA has already
written the data.

## 2. The wire format, as the loader sees it

`rkflashtool.c` sends a 31-byte command (`static uint8_t cmd[31], res[13]`,
`rkflashtool.c:92`):

| offset | content | written by |
|---|---|---|
| 0–3 | `"USBC"` | `memcpy(cmd, "USBC", 4)` |
| 4–7 | random token | `SETBE32(cmd+4, r)` |
| 8–11 | 0 | `memset` |
| 12–15 | **command id, big-endian u32** | `SETBE32(cmd+12, command)` |
| 16 | flag | |
| **17–20** | **offset / address, big-endian u32** | `SETBE32(cmd+17, offset)` |
| 21 | 0 | |
| **22–23** | sector count, big-endian u16 — but the loader uses the field as a **byte** count (§4.1) | `SETBE16(cmd+22, nsectors)` |
| **22–25** | **`send_exec` overwrites 22–25 with the second address, big-endian u32** | `SETBE32(cmd+22, parm_addr)` |
| 26–30 | 0 | |

The loader's copy of the command lives at **`0x6009a940`** (FlashBoot) and at
**`0x6000db20`** (rk29usbplug). Both loaders validate the tag before
dispatching (FlashBoot file `0x2c7c`; rk29usbplug file `0x17d8`, the same shape
with `cmp r1,#8` instead of `cmp r1,#4`): the first four bytes must be
`"USBC"` (`0x43425355`), `cmd[13] < 4` and `cmd[14] ≤ 0x10`. Both bounds hold
for every RKFT command id, because `cmd[13] = 0` and `cmd[14] = 0x06` or `0x0a`.

**The dispatcher selects on `cmd[15]` — the low byte of the big-endian command
id.** For `0x00000a19` that byte is `0x19`.

## 3. The USB loader (`rk29usbplug`) has no SDRAM verbs

File `0x16d0` (elided lines marked `…`):

```
0x16dc  ldrb     r0, [r0, #0xf]        ; r0 = cmd[15] = command sub-code
0x16e4  cmp      r0, #0xb
0x16f0  cmp      r0, #7
0x16f4  addlo    pc, pc, r0, lsl #2    ; table base = 0x16fc (A+8)
0x16f8  b        #0x1750               ; default
0x1718  cmp      r0, #0x21
0x1724  cmp      r0, #0xc
0x172c  cmp      r0, #0x1a
0x1734  cmp      r0, #0x1b
0x1740  cmp      r0, #0x22
0x1748  cmp      r0, #0xff
0x1750  mov      r1, #0                ; default arm: status = 1 (error)
0x1754  mov      r0, #1
```

`dispatch.py` on this function returns:

```
0x16a8 : 0x00   0x1654 : 0x01   0x163c : 0x02   0x15dc : 0x03
0x15cc : 0x04   0x15a4 : 0x05   0x1568 : 0x06   0x1488 : 0x0b
0x1470 : 0x0c   0x14ec : 0x1a   0x142c : 0x1b   0x139c : 0x21
0x1370 : 0x22   0x14c4 : 0xff
<error arm> : 0x07..0x0a, 0x0d..0x20, 0x23..0xfe
```

`0x17` (READSDRAM), `0x18` (WRITESDRAM) and `0x19` (EXECUTESDRAM) are **not in
the list**. The two handlers that *are* present anchor the numbering: `0x1a →
0x14ec` builds the flash-info structure and ships `0x200` bytes to the host ⇒
`READFLASHINFO` (`0x8000061a`); `0x1b → 0x142c` returns `0x10` bytes of chip
info ⇒ `READCHIPINFO` (`0x8000061b`). So the USB loader speaks the same RKFT
dialect with the same numbering — it simply has no RAM verbs, and `rkflashtool`'s
`m`/`M`/`B` cannot be answered by it.

## 4. The factory bootloader (`FlashBoot`) does implement them

File `0x2ad0` — the same shape, with a second jump table:

```
0x2aec  ldrb     r0, [r0, #0xf]        ; r0 = cmd[15]
0x2af0  cmp      r0, #0x16
0x2b00  addlo    pc, pc, r0, lsl #2    ; table base = 0x2b08 (A+8)
0x2b60  cmp      r0, #0x1c
0x2b6c  sub      r0, r0, #0x17
0x2b74  addlo    pc, pc, r0, lsl #2    ; table base = 0x2b7c (A+8)
0x2b78  b        #0x2bbc               ; default arm (r0' >= 5)
0x2b7c  b        #0x2c20               ; r0 = 0x17 -> 0x26fc
0x2b80  b        #0x2c28               ; r0 = 0x18 -> 0x26c4
0x2b84  b        #0x2c30               ; r0 = 0x19 -> 0x268c
0x2b88  b        #0x2c00               ; r0 = 0x1a -> 0x283c
0x2b8c  b        #0x2c58               ; r0 = 0x1b -> 0x2558
```

`dispatch.py`:

```
0x2a28 : 0x00   0x29d4 : 0x01   0x29bc : 0x02   0x296c : 0x03
0x2910 : 0x04   0x2888 : 0x05   0x263c : 0x06   0x25b0 : 0x0b
0x2598 : 0x0c   0x27e0 : 0x14   0x2750 : 0x15   0x2738 : 0x16
0x26fc : 0x17   0x26c4 : 0x18   0x268c : 0x19   0x283c : 0x1a
0x2558 : 0x1b   0x2534 : 0x1c
<error arm> : 0x07..0x13, 0x1d..0x20, 0x23..0xfe
```

(The emulator models `b`/`bl`/conditional branches and `ADDLO`, but not the
conditional move `moveq` at `0x2b94`, so the listing stops at `0x1c`; the tail
arms at `0x2b90`–`0x2bb8` do handle `0x1e`, `0x21`, `0x22` and `0xff`. This
affects neither `0x18` nor `0x19`.)

**Cross-check of the table base.** `0x06 → 0x263c` is unambiguous: that handler
computes a sector address from `cmd[17..20]`, a sector count from `cmd[22..23]`
and calls the flash driver's erase entry point — i.e. `ERASESECTORS`
(`0x00000a06`). It sits at table slot `0x2b08 + 4×6 = 0x2b20`, which fixes the
base at `A+8` exactly as the `ADDLO` semantics require. The second table
therefore also starts at `A+8 = 0x2b7c`, and `0x18 → 0x26c4`, `0x19 → 0x268c`.

### 4.1 `0xa18` — WRITESDRAM (file `0x26c4`)

```
0x26c4  push     {r4, lr}
0x26cc  ldr      r4, [pc, #0x784]      ; 0x6009a940 (command buffer)
0x26d4  bl       #0x2420               ; build the 13-byte response header
0x26d8  ldr      r0, [pc, #0x76c]      ; 0x6009a430 (USB state struct)
0x26e0  str      r1, [r0, #4]          ; state[4]    = 0   (byte counter)
0x26e8  str      r1, [r0, #0x10]       ; state[0x10] = 2   ("write mode")
0x26ec  add      r1, r4, #0x240        ; r1 = 0x6009ab80 (bulk staging buffer)
0x26f0  ldrh     r0, [r4, #0x16]       ; r0 = cmd[22..23] (length)
0x26f8  b        #0x30b0
```

The payload itself arrives in the *next* USB OUT transfer, handled by the state
machine at file `0x2cb4`:

```
0x2d08  cmp      r1, #2                ; state[0x10] == 2 -> write phase
0x2d0c  beq      #0x2dc4
0x2dc4  cmp      r4, r2                ; cmd[22..23] vs bytes received so far
0x2dc8  bhi      #0x2e0c
0x2dcc  add      r0, r6, #0x11
0x2dd0  blx      #0x19a34             ; get_le32(&cmd[17])
0x2dd4  add      r6, r0, #0x60000000  ; *** destination = address + SDRAM base ***
0x2dd8  ldr      r0, [pc, #0x8c]      ; 0x6009ab80 (staging buffer)
0x2de0  bl       #0x15a00             ; D-cache clean of the staging buffer
0x2dec  ldr      r2, [r5, #4]         ; byte offset so far
0x2df0  bl       #0xd14c              ; memcpy(dest, staging, offset)
0x2df8  mov      r1, #0x200
0x2e00  blx      #0x19812             ; zero-fill 0x200 bytes past the payload
```

**⇒ the WRITESDRAM address on the wire is relative to `0x60000000`; the loader
adds the base back.** `rkflashtool M` subtracts it host-side — the two cancel
exactly, and `rkflashtool M 0x60408000 …` writes to `0x60408000`.

The length field `cmd[22..23]` is nominally the sector count, but the loader
uses it as a **byte count**: the write phase compares it against the number of
bytes received so far (`cmp r4, r2`, file `0x2dc4`) and uses it as the DMA
length. `rkflashtool M` puts exactly that there (`sizeRead`, up to
`RKFT_BLOCKSIZE = 0x4000` bytes per command); the DMA length is then rounded up
to the controller granularity by `0x1a6a4`.

### 4.2 `0xa19` — EXECUTESDRAM (file `0x268c`–`0x26c0`)

`0x268c` and `0x26a0` are **one function**: the `bl 0x23e0` at `0x269c` returns
into `0x26a0`, and the `pop {r4, pc}` at `0x26c0` returns to the dispatcher.

```
0x268c  mov      r1, #0
0x2690  push     {r4, lr}
0x2698  bl       #0x2420               ; response header, status 0
0x269c  bl       #0x23e0               ; send the 13-byte response; returns here
0x26a0  ldr      r4, [pc, #0x7a4]      ; 0x6009a430 (USB state struct)
0x26a4  ldr      r0, [r4, #8]          ; state[8]
0x26a8  add      r0, r0, #0x60000000   ; *** relative -> absolute ***
0x26ac  str      r0, [r4, #8]          ; state[8] = state[8] + 0x60000000
0x26b0  ldr      r0, [pc, #0x7b0]      ; 0x6009a951 = &cmd[17]
0x26b4  blx      #0x19a34             ; get_le32(&cmd[17])
0x26b8  add      r0, r0, #0x60000000   ; *** relative -> absolute ***
0x26bc  str      r0, [r4, #0xc]        ; state[0xc] = cmd[17..20] + 0x60000000
0x26c0  pop      {r4, pc}
```

**Address #1** = `cmd[17..20]` — the command's `offset` field, which is where
`rkflashtool send_exec` puts its *first* argument (`krnl_addr`), relative to the
SDRAM base. It ends up in `state[0xc]` as an absolute address.

**Address #2** is *not* `cmd[22..25]`. It is read earlier, in the USB receive
path, by a special case for exactly this command:

```
0x2d28  ldr      r0, [pc, #0x128]      ; 0x6009a940 (command buffer)
0x2d30  bl       #0x15a00             ; D-cache clean of the 31-byte command
0x2d34  ldrb     r0, [r6, #0xf]        ; r6 = 0x6009a940 ; r0 = cmd[15]
0x2d38  cmp      r0, #0x19             ; *** EXECUTESDRAM? ***
0x2d3c  bne      #0x2d60
0x2d40  ldr      r0, [pc, #0x124]      ; 0x6009ab80
0x2d44  ldrh     r1, [r0, #0x18]       ; u16 @ 0x6009ab98
0x2d48  ldrb     r2, [r0, #0x17]       ; u8  @ 0x6009ab97
0x2d4c  rev16    r1, r1
0x2d50  ldrb     r0, [r0, #0x16]       ; u8  @ 0x6009ab96
0x2d54  bfi      r1, r2, #0x10, #0x10
0x2d58  orr      r0, r1, r0, lsl #24
0x2d5c  str      r0, [r5, #8]          ; state[8] = BE u32 @ 0x6009ab96
```

The four bytes at **`0x6009ab96`** are assembled as
`b[0x6009ab96]<<24 | b[0x6009ab97]<<16 | b[0x6009ab98]<<8 | b[0x6009ab99]` — a
**big-endian u32**, the opposite byte order to the command's own `offset` field.
`0x6009ab80` is the loader's bulk staging buffer (command buffer `0x6009a940` +
`0x240`); it is what the WRITESDRAM data phase stages the host's payload in, and
what the READFLASHINFO handler fills (`0x283c`/`0x286c`). **So the second
address is whatever the host last left in that staging buffer, at offset
`0x16`.**

Everything else the loader does with the command is byte-order normalisation
before dispatch (`0x2d60`–`0x2da0`): `get_le32(&cmd[17])`, `rev`, `put_le32(&cmd[17])`
— converting the big-endian wire value into the little-endian form the rest of
the loader reads with plain `ldr`; then a length normalisation of
`cmd[22..23]` (`0x23c8`); then the tag check (`0x2c7c`) and `b 0x2ad0`.

**⇒ `rkflashtool`'s second argument (`parm_addr`, `cmd[22..25]`) is never read
as an address by the `EXECUTESDRAM` arm.** The loader's second address is the
big-endian u32 at `0x6009ab96`.

## 5. What the `EXECUTESDRAM` path does *not* do

The Rockchip parameter-block parser is at file `0x15f20`. It compares the line
against a table of tag names with `memcmp` (`0x195e4`) and, on a match, parses
the value with `strtoul` (`0x15cbc`):

```
0x15f2c  add r1, pc, #0x31c   ; 0x16250 = "MAGIC:"        len 6
0x15f48  add r1, pc, #0x308   ; 0x16258 = "ATAG:"         len 5
0x15f90  add r1, pc, #0x2e0   ; 0x16278 = "KERNEL_IMG:"   len 11
0x15fa8  add r1, pc, #0x2d4   ; 0x16284 = "BOOT_IMG:"     len 9
```

(the same shape for `MACHINE:` `0x16260`, `CHECK_MASK:` `0x1626c`,
`RECOVERY_IMG:` `0x16290`, `MISC_IMG:` `0x162a0`, `RECOVER_KEY:` `0x162ac`).

The stores it performs:

| tag | value offset in the line | stored into |
|---|---|---|
| `ATAG:` | +5 | `param[0x08]` (the ATAG block address) |
| `KERNEL_IMG:` | +11 | `param[0x10]` (the kernel load address) |
| `BOOT_IMG:` | +9 | `param[0x14]` |
| `RECOVERY_IMG:` | +13 | `param[0x18]` |
| `MISC_IMG:` | +9 | `param[0x0c]` |
| `MACHINE:` | +8 | `param[0x04]` (u16) |
| `CHECK_MASK:` | +11 | `param[0x2c]` |

```
0x160bc  ldr      r0, [sp, #4]      ; "ATAG:" arm
0x160c0  add      r0, r0, #5
0x160c4  bl       #0x15cbc          ; strtoul
0x160c8  str      r0, [r4, #8]      ; param[8] = ATAG address
0x160f8  ldr      r0, [sp, #4]      ; "KERNEL_IMG:" arm
0x160fc  add      r0, r0, #0xb
0x16100  bl       #0x15cbc
0x16108  str      r0, [r4, #0x10]   ; param[0x10] = kernel address
```

**This parser is not on the USB path.** Its **only** branch target in the whole
blob is the conditional call at file `0x166c0` (`branches.py` over every
`b*`/`bl*` immediate in `FlashBoot.dec.bin` finds `0x15f20` reached from
`0x166c0` and nowhere else) — in the routine that reads the parameter block *out
of flash* (the same region that holds the `initrd=`, `kernel`, `boot`,
`recovery`, `system`, `backup` partition-name strings at `0x15d74`–`0x15db0` and
`mtdparts=` at `0x16a88`):

```
0x166b0  cmp      r0, #0
0x166b4  cmpne    r0, #0x23
0x166c0  blne     #0x15f20          ; parse one "TAG: value" line
```

The `EXECUTESDRAM` arm (`0x268c`–`0x26c0`, reached only from the dispatcher arm
`0x2c30`→`0x2c34`) and the USB receive path (`0x2d28`–`0x2d80`) never call it.
**The USB boot path takes no parameter block from the host.**

For reference, the *flash* parameter block is a different thing and is
byte-compatible with the tool's own `rkparametersblock` output (`E-053`):
`"PARM"` + u32 LE length + text + u32 LE CRC32 (`rkcrc.c:45`
`static const char headers[2][4] = { "KRNL", "PARM" };`, `rkcrc.c:97`
`PUT32LE(buf+4, st.st_size)`, `rkcrc.c:106` `PUT32LE(buf, crc)`), where the text
is the `TAG: value` list the parser above expects — `rkparameters` writes it as
`echo "$j: $k"` (`rkparameters:90`), i.e. **with a colon**, not the `=` form
used by the repository's `research/factory-firmware/extracted/parameter.txt`.
(The `MAGIC:` *tag* inside that text carries `0x5041524B` = `"PARK"`; the
`"PARM"` magic of `E-053` is the outer container that `rkcrc` adds.)

**A side finding on `E-029c`** (not needed for the question, recorded because it
falls out of the same sources): `rkparameters` has two kernel-address
defaults — the generic fallback `KERNEL_IMG=0x60008000` (`rkparameters:63-66`)
and the `arnova7g2` profile's `KERNEL_IMG=0x60408000` with `MACHINE=2929`,
`MANUFACTURER=RK29SDK` (`rkparameters:77-82`), which is exactly this board's own
`KERNEL_IMG` (`E-023`) and parameter block. So `0x60008000` is plausibly where
the *tool* would write the field and `0x60408000` what the *board* carries —
an `INFERRED` reading of `E-029c`, not a settled one.

## 6. Claim table

| # | claim | label | why |
|---|---|---|---|
| 1 | `rk29usbplug` (the USB loader) implements **no** `0xa17`/`0xa18`/`0xa19`; `rkflashtool M`/`B` cannot be served by it | **VERIFIED** | dispatcher at file `0x16d0` decoded and executed by `dispatch.py`; the `0x1a`/`0x1b` arms are confirmed as READFLASHINFO / READCHIPINFO |
| 2 | `FlashBoot` implements `0x18` at file `0x26c4`, `0x19` at file `0x268c`–`0x26c0`, `0x17` at file `0x26fc` | **VERIFIED** | `dispatch.py` on the dispatcher at `0x2ad0`; the table base is fixed independently by the `0x06`→ERASESECTORS handler |
| 3 | the WRITESDRAM address is **relative to `0x60000000`**; the loader adds the base back | **VERIFIED** | `add r5/r6, r0, #0x60000000` at file `0x2710` and `0x2dd4` |
| 4 | WRITESDRAM copies the bulk-OUT payload to that address and then zero-fills `0x200` bytes past it | **VERIFIED** | file `0x2dc4`–`0x2e00` (`memcpy` `0xd14c`, `memset` `0x19812`) |
| 5 | WRITESDRAM's length is the u16 at `cmd[22..23]`, used as a **byte** count | **VERIFIED** | `ldrh r0,[r4,#0x16]` at `0x271c` and `0x26f0`; the write phase compares it against the received byte count at `0x2dc4` |
| 6 | EXECUTESDRAM takes **two** addresses and adds `0x60000000` to **both** | **VERIFIED** | file `0x26a4`–`0x26bc` |
| 7 | address #1 comes from the command's `offset` field `cmd[17..20]` (where `rkflashtool` puts `krnl_addr`) and lands in `state[0xc]` | **VERIFIED** | file `0x26b0`–`0x26bc`; the field is `cmd[17..20]` in the tool's source too |
| 8 | address #2 comes from a **big-endian u32 at `0x6009ab96`** (the bulk staging buffer `0x6009ab80` + `0x16`) and lands in `state[8]` | **VERIFIED** | file `0x2d34`–`0x2d5c`, including the `rev16`/`bfi`/`orr` byte assembly |
| 9 | `rkflashtool`'s **second** argument (`parm_addr`, `cmd[22..25]`) is **not read as an address** by the EXECUTESDRAM arm | **VERIFIED** | the arm at `0x268c`–`0x26c0` touches only `cmd[17..20]`; `cmd[22..23]` is read as a *length* elsewhere |
| 10 | the EXECUTESDRAM path does **not** parse a Rockchip parameter block | **VERIFIED** | the tag parser `0x15f20` has exactly one call site (`0x166c0`, the flash-boot path); neither `0x268c` nor `0x2d28`–`0x2d80` reaches it |
| 11 | address #2 is therefore **not** a `PARM` block and **not** a parsed ATAG pointer; it is a plain RAM address | **VERIFIED** (by exclusion, from 8–10) | |
| 12 | the loader's *normal* boot path is the one that builds the ATAG block: `ATAG:` → `param[8]` (0x60000800), `KERNEL_IMG:` → `param[0x10]` (0x60408000) | **CORROBORATED** | the parser stores at file `0x160c8` / `0x16108`; the values are `E-022`/`E-023`; the ATAG block is built and the kernel entered at file `0x178bc`–`0x179d4` (`bx ip` with `r2` = the ATAG block, `r0` = 0) |
| 13 | **which** of `state[8]` / `state[0xc]` is the kernel entry and which is the ATAG pointer | **UNKNOWN** | the consumer was not located: `state[8]` (`0x6009a438`) has **no** literal reference anywhere in the blob and no other reader through the state pointer was found; `state[0xc]` is only cleared at `0x1cd4` and `0x19108` |
| 14 | what the host must put at `0x6009ab96`, and how it gets there | **UNKNOWN** | the staging buffer is written by the WRITESDRAM data phase and by the READFLASHINFO handler; nothing in the blob writes `0x6009ab96` except the host |
| 15 | whether the ATAG block must be pre-built by the host for the exec path | **UNKNOWN** | follows from 13 |
| 16 | `rkflashtool`'s `l`/`L` verbs still work as documented (DDR init + USB loader in mask-ROM mode) | **CORROBORATED** | the tool's own source (`E-217`); nothing in the loader contradicts it — but the USB loader it loads has no RAM verbs |
| 17 | the `EXECUTESDRAM` arm is reached only when the **factory bootloader** is the code running over USB | **INFERRED** | `rk29usbplug` (mask-ROM/USB-loader path) has no `0x19`; `FlashBoot` is the bootloader that would be running if the device booted into it |
| 18 | the parser `0x15f20` has exactly one call site in the whole blob (`0x166c0`, the flash-boot path) | **VERIFIED** | exhaustive scan of every conditional and unconditional branch with an immediate target in `FlashBoot.dec.bin` |
| 19 | `rkflashtool`'s generic default `KERNEL_IMG=0x60008000` is a *tool* fallback and `0x60408000` is the RK29SDK profile's value — a candidate resolution of `E-029c` | **INFERRED** | `rkparameters:63-66` (fallback) vs `rkparameters:77-82` (`arnova7g2` case, `MACHINE=2929`, `MANUFACTURER=RK29SDK`, `KERNEL_IMG=0x60408000`); the board's own block agrees with the profile |

## 7. The command sequence this implies

**What does not work.** `rkflashtool l` + `rkflashtool L` + `rkflashtool M` +
`rkflashtool B` against the USB loader this board's RKFW contains. `L` loads
`rk29usbplug`, which answers `M` and `B` with its "unknown command" error arm
(file `0x1750`): status byte 1 in the 13-byte response. This is a property of
the binary, not of the tool.

**What the bytes do support.** The full RKFT set — including `M` and `B` — is
implemented by `FlashBoot`, the factory bootloader. So the RAM boot has to be
driven against a device that is **running the factory bootloader over USB**, not
one sitting in the mask ROM with `rk29usbplug` loaded. (How to get there —
bootloader → USB-download mode — is outside what these two blobs answer; note
that the bootloader also carries a second, unrelated protocol of its own at file
`0x15704`, "Rockchip Usb Mp3", with a different sub-code set.)

Against that bootloader the sequence is (`m`/`M`/`B` each take exactly two
arguments, `offset` and `size`, both parsed by `strtoul(…, NULL, 0)` so hex is
fine; the payload for `M` arrives on **stdin**, per `E-217`):

```
# 1. put the kernel image in RAM
#    rkflashtool M 0x60408000 <bytes> < kernel.bin
#    the loader computes  dest = (0x60408000 - 0x60000000) + 0x60000000 = 0x60408000
#    -> 0x60408000 is E-023, the board's own KERNEL_IMG
#    the payload is sent in 0x4000-byte chunks; the per-command length field
#    (cmd[22..23]) is the byte count of the chunk, and the loader zero-fills
#    0x200 bytes past each chunk

# 2. tell the loader to execute
#    rkflashtool B 0x60408000 <second-addr>
#    -> cmd[17..20] = 0x60408000 - 0x60000000 = 0x04048000   (address #1)
#    -> cmd[22..25] = <second-addr> - 0x60000000              (IGNORED by the loader)
#    -> the loader's second address is the BE u32 at 0x6009ab96:
#         0x6009ab96 .. 0x6009ab99  =  big-endian (<second-addr> - 0x60000000)
```

So the bytes that must be in device RAM for step 2 are:

| what | where | size | order |
|---|---|---|---|
| the second address (relative to `0x60000000`) | **`0x6009ab96`** | 4 bytes | **big-endian** |

and it must have been left there by a preceding WRITESDRAM whose payload covered
`0x6009ab80 + 0x16` (the loader's bulk staging buffer), or by any other path
that writes that buffer. The kernel image itself must be at `0x60408000`
(`0x04048000` relative), and the loader adds the base itself.

**This sequence is NOT to be run yet.** Three of its inputs are still `UNKNOWN`
(§6, rows 13–15: which address is the kernel, which the ATAG pointer, and
whether the ATAG block must be pre-built), and running it against the board
would disturb a device that is currently doing a power measurement.

## 8. What remains open, and the one measurement that would settle it

Open:

1. **Which stored address is the kernel entry and which is the ATAG pointer**
   (`state[0xc]` from `cmd[17..20]` vs `state[8]` from `0x6009ab96`). The
   consumer of the two state fields was not found; `state[8]` has no other
   reader in the blob. The convention that the *first* RKFT argument is the
   kernel entry makes `cmd[17..20]` the kernel, but that is an inference from
   the tool's argument names, not from the loader.
2. **Whether the ATAG block must be built by the host** for the exec path. The
   normal boot path builds it at the address from `ATAG:` (`0x60000800`,
   `E-022`) — but that path is the flash-boot path, and the exec arm does not
   touch it.
3. **What populates `0x6009ab96`** in a working session, and whether the exec
   word is meant to be the ATAG pointer, the parameter-block pointer or
   something else.
4. Whether `rkflashtool`'s `parm_addr` argument was ever meaningful for this
   loader family (it is not read here), or whether it belongs to a different
   generation of the protocol.

**The single measurement that settles (1)–(3).** One `rkflashtool B` against
the **factory bootloader** over USB, with the loader's UART console captured and
with a marker written into RAM first:

1. write a recognisable pattern with `rkflashtool M` — at
   `0x6009ab80 + 0x16` a chosen address, and a filled ATAG block;
2. issue `rkflashtool B 0x60408000 <marker-addr>`;
3. capture the UART output and note the address the loader reports entering,
   and whether it jumps to `0x60408000` or to the address taken from
   `0x6009ab96`.

If the loader jumps to the word at `0x6009ab96` rather than to `cmd[17..20]`,
the two roles are settled in one run; the UART line the factory bootloader prints
(`"%d Starting kernel...@0x%x"`, file `0x17b50`) gives the entry address
directly. **Not performed** — the device is busy, and the flash `P`/`w`/`j`/`e`
verbs are forbidden by `AGENTS.md`.

## 9. The consumer does not exist — the exec arm is a stub (2026-11-09)

§6 row 12 left the consumer of `state[8]` / `state[0xc]` unfound. It is now
found: **there is none**, and that is the answer, not a gap in the search.

The `EXECUTESDRAM` arm (`0x268c`–`0x26c0`) does what §4.2 says — it parks two
absolute addresses in the USB state struct at `0x6009a430` — and returns. The
**only** read of `state[0xc]` in the whole binary is at file `0x1cd8`, in the
USB event loop:

```text
0x001cd4  ldr      r0, [pc, #0x534]      ; 0x6009a43c = state + 0xc
0x001cd8  ldr      r1, [r0]              ; the value the exec arm parked
0x001cdc  cmp      r1, #0
0x001ce0  strne    r6, [r0]              ; non-zero -> CLEAR it (r6 = 0)
0x001ce4  beq      #0x2230
0x001ce8  b        #0x227c               ; and carry on with the USB
```

The value is **compared against zero and thrown away**: `state[0xc]` is a
one-shot "pending request" flag, not an address. The same field is cleared
again when the loader enters RockUsb mode (`0x1910c`).

### 9.1 The one kernel entry, and who may call it

The loader has exactly **one** way into a kernel: `start_linux` at file
`0x178bc`, ending in `bx ip` (`0x179d4`):

```text
0x0178c0  mov      r6, r0                ; the kernel address
0x0178c8  mov      sb, r1                ; the MACHINE id
0x0178cc  mov      r4, r2                ; the ATAG base
0x0179bc  msr      cpsr_c, #0xd3         ; ARM state, IRQ/FIQ off
0x0179c0  ldr      r2, [r5, #0xc]        ; r2 = the ATAG block
0x0179c4  mov      r1, sb
0x0179c8  mov      ip, r6
0x0179cc  mov      r0, #0                ; r0 = 0
0x0179d4  bx       ip                    ; <=== into the kernel
```

Its three callers are `0x17ec4` (boot from flash), `0x183c4` (the
`ANDROID!` boot image) and `0x1891c` (recovery) — **all flash-boot paths**,
and all three load the factory kernel out of NAND into `0x60408000` before
they jump. An exhaustive census of every register-branch in the binary, in
both ARM and Thumb state (`bx`/`blx` to a register, `mov pc`, `ldr pc`), finds
no other way into a kernel.

### 9.2 What this means for the RAM boot

`rkflashtool B` against this loader **records the request and does nothing**:
the RAM image is written (`M` works — verified on the device) and the jump
never happens. The 2026-11-09 run measured exactly that (`E-222`,
`docs/flashing/RAM-BOOT-BRIEF.md` §9).

### 9.3 The handover contract, for whoever gets a working jump

Should a path that jumps be found, the loader's own writer settles what the
kernel receives (`E-224`): `r0 = 0`, `r1 =` the MACHINE id (2929 on this
board), `r2 =` the ATAG block pointer, and the block is
`{ u32 size; u32 tag; }` with the size in **4-byte words** — the loader
writes `size = 5`, `ATAG_CORE` for its first tag, and advances its cursor by
`size * 4` bytes. It builds **only** `ATAG_CORE` and the terminator — no
`ATAG_MEM`.

---

---

**Reproducing this.** `python3 /tmp/exec-sdram/dispatch.py` prints both dispatch
maps; `python3 /tmp/exec-sdram/branches.py /tmp/loader-out/FlashBoot.dec.bin
0x15f20 0x268c 0x26c4 0x26fc` prints the branch map; `win.py` and `ldrefs.py`
(§1) give the disassembly and the literal pool. Nothing was executed on the
device and nothing was flashed. The decrypted blobs are the same artefacts
`research/kernel/LOADER-NAND-RECOVERY.md` used (SHA-256 in §1), so the file
offsets quoted here are directly comparable with that note and with `E-213`.
