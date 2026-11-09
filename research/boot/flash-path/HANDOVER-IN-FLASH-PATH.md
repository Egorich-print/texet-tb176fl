# Flash-path kernel handover: what r0/r1/r2 are when the loader jumps into the kernel

**Scope.** `FlashBoot.dec.bin` (Rockchip RK29xx factory bootloader, decrypted from
`teXet_TB-176FL_firmware_v1.0.img`). Read-only static analysis; **no hardware was
touched** (no `rkflashtool`, no `adb`, no UART, no USB). All file offsets below are
offsets in `/tmp/loader-out/FlashBoot.dec.bin` (111 104 bytes, SHA-256 `02efef9d…64c1`
per `loader-facts.json`).

---

## 1. Question & method

**Question.** On the **flash-boot** path (the loader reads the parameter block from
NAND and boots the factory kernel), what exactly are `r0`, `r1` and `r2` at the
instruction that transfers control to the kernel, and where does each value come from?

**Method.**

| tool | use |
|---|---|
| `capstone 5.0.7` (ARM + Thumb, little-endian) | linear sweep of the whole blob; `skipdata` for embedded data/pools |
| literal-pool decoder | every `ldr rX,[pc,#imm]` / `add rX,pc,#imm` resolved to its pool slot and value |
| branch census | every `b`/`bl` with an immediate target, ARM **and** Thumb; plus a search for the two entry addresses as raw 32-bit literals (to catch jump tables) |
| helper identification | `0x19638` = `strcpy`, `0x19688` = `strlen`, `0x195b8` = `strstr`, `0x195e4` = `memcmp`, `0x16a94` = `copy-with-truncation(dst,len,src)`, `0x19856` = `memset` — each read out of its own bytes |

**One decoding correction worth recording** (it changes the reading of the tag
parser): on ARM, `push {r0,r1,r4,lr}` (encoding `0xe92d4013`) stores the
**lowest-numbered register at the lowest address**, i.e. `[sp+0]=r0`,
`[sp+4]=r1`, `[sp+8]=r4`, `[sp+12]=lr`. The Rockchip tag parser at `0x15f20`
therefore reads its **input string from `[sp+4]`, i.e. from `r1`**, and uses
`r4 = arg0` as the destination struct — which is exactly how its single call site
(`0x166c0`) sets it up (`mov r0, r8` = struct, `mov r1, r7` = the line just read
from flash).

---

## 2. Register-by-register table

The kernel entry is `start_linux` at file `0x178bc`; the transfer is `bx ip` at
file `0x179d4`. `start_linux` takes four arguments and *re-shuffles* them before
the branch.

| register | value at `bx ip` (`0x179d4`) | source | label | address |
|---|---|---|---|---|
| **`r0`** | **`0x00000000`** | **literal** — `mov r0, #0` at file `0x179cc`. Not a boot-mode, boot-reason or "flags" value. | `VERIFIED` (instruction bytes) | `0x179cc` |
| **`r1`** | **`0x00000B71` = 2929** | the 16-bit machine id, loaded by the *caller* from the parameter struct (`ldrh r1,[r4,#4]` at file `0x18914`), moved into `sb` at `0x178c8` (`mov sb, r1`) and restored to `r1` at `0x179c4` (`mov r1, sb`) | `VERIFIED` | load `0x18914` → `0x178c8` → `0x179c4` |
| **`r2`** | **`0x60000800`** | the ATAG base pointer, also loaded by the caller (`ldr r2,[r4,#8]` at file `0x1890c`), stored into the loader's ATAG-cursor struct at `0x17930` (`str r4,[r5,#0xc]`) and read back at `0x179c0` (`ldr r2,[r5,#0xc]`) | `VERIFIED` | `0x1890c` → `0x17930` → `0x179c0` |
| `ip` (target) | `0x60408000` | the kernel entry address = parameter struct `KERNEL_IMG` (`ldr r0,[r4,#0x10]` at `0x18918`), moved to `r6` at `0x178c0` and to `ip` at `0x179c8` (`mov ip, r6`) | `VERIFIED` | `0x18918` → `0x178c0` → `0x179c8` |
| `r3` (arg to `start_linux`, **not** preserved) | pointer to the command line | `add r3, r4, #0x30` at `0x18910` — the parameter struct's `CMDLINE` buffer | `VERIFIED` | `0x18910` |

### 2.1 Where each value originates (the flash path, end to end)

```
flash parameter block (NAND)
   │  read line-by-line by the driver at 0x16664
   │  (read_line at 0x16384; tag parser at 0x15f20)
   ▼
parameter struct  @ 0x6035ba60          (literal pool 0x18e10)
   │  +0x00 MAGIC          ← "MAGIC:"        0x161d4  str r0,[r4]
   │  +0x04 MACHINE  (u16) ← "MACHINE:"      0x160dc  strh r0,[r4,#4]      → 0x0B71 = 2929
   │  +0x08 ATAG           ← "ATAG:"         0x160c8  str r0,[r4,#8]       → 0x60000800
   │  +0x0c MISC_IMG       ← "MISC_IMG:"     0x16148  str r0,[r4,#0xc]
   │  +0x10 KERNEL_IMG     ← "KERNEL_IMG:"   0x16108  str r0,[r4,#0x10]     → 0x60408000
   │  +0x14 BOOT_IMG       ← "BOOT_IMG:"     0x16120  str r0,[r4,#0x14]
   │  +0x18 RECOVERY_IMG   ← "RECOVERY_IMG:" 0x16134  str r0,[r4,#0x18]
   │  +0x2c CHECK_MASK     ← "CHECK_MASK:"   0x160f0  str r0,[r4,#0x2c]
   │  +0x30 CMDLINE        ← "CMDLINE:"      0x1634c  add r0,r4,#0x30 + strcpy
   │  +0x10400 FIRMWARE_VER← "FIRMWARE_VER:" 0x16378  add r0,r4,#0x10400 + strcpy
   ▼
flash-boot function 0x187e0 (r0 = 0x6035ba60), called from 0x190fc and 0x02340
   │  0x1890c  ldr  r2,[r4,#8]      ; ATAG
   │  0x18910  add  r3,r4,#0x30     ; CMDLINE
   │  0x18914  ldrh r1,[r4,#4]      ; MACHINE  → 2929
   │  0x18918  ldr  r0,[r4,#0x10]   ; KERNEL_IMG → 0x60408000
   │  0x1891c  bl   0x178bc        ; start_linux
   ▼
start_linux 0x178bc  →  msr cpsr_c,#0xd3  →  r0=0, r1=2929, r2=ATAG, ip=kernel  →  bx ip
```

### 2.2 Answers to the specific sub-questions

| question | answer | label |
|---|---|---|
| Is `r1` the machine id 2929? | **Yes** — `2929 = 0x0B71`, read as a **16-bit** value (`ldrh`) from the parameter struct's `MACHINE` field. | `VERIFIED` |
| Is 2929 taken from the parameter block, or compiled in? | **Taken from the parameter block.** The value is parsed at file `0x160d8` (`bl 0x15cbc` = `strtoul`) from the line beginning `MACHINE:` and stored with `strh` at `0x160dc`. There is **no literal 2929 / 0x0B71 anywhere in the binary**. | `VERIFIED` |
| Is 2929 possibly `MACHINE_ID: 007`? | **No.** `MACHINE_ID`, `MACHINE_MODEL` and `MANUFACTURER` are **not** in the parser's tag table (the recognised tags are exactly `MAGIC:`, `ATAG:`, `MACHINE:`, `CHECK_MASK:`, `KERNEL_IMG:`, `BOOT_IMG:`, `RECOVERY_IMG:`, `MISC_IMG:`, `RECOVER_KEY:`, `PWR_HLD:`, `COMBINATION_KEY:`, `WAV_ADDR:`, `CMDLINE:`, `FIRMWARE_VER:` — pool `0x16250`–`0x162f4`); those three lines are silently ignored. | `VERIFIED` |
| Is `r2` the ATAG pointer `0x60000800`? | **Yes** — it is the parameter block's `ATAG:` field, parsed at `0x160c4` and stored at `+0x08`, loaded at `0x1890c` and handed over unchanged at `0x179c0`. | `VERIFIED` |
| Does the loader honour a *different* ATAG address? | **Yes, verbatim.** The parser stores the parsed number with no masking, alignment or range check (unlike `WAV_ADDR:`, which *is* range-checked at `0x1620c`), and `start_linux` writes the tag list at whatever address it was given (`0x17930`–`0x179b4` all use `r4` = the passed pointer). A parameter block naming a different `ATAG:` would move the whole list. ⇒ **the kernel must use `r2`, never a hard-coded `0x60000800`.** | `VERIFIED` |
| Is `r0` zero? | **Yes — a plain `mov r0, #0` at `0x179cc`.** Not a boot-mode, boot-reason, "reset cause" or "usb vs flash" value; the loader keeps no such flag in the register file at the branch. | `VERIFIED` |

---

## 3. The ATAG block the loader writes

`start_linux` builds the list **in place at the address passed in `r2`**
(= `0x60000800` on this board). The tag values come from exactly two literal-pool
slots in the whole binary — a scan of every 4-byte-aligned word in the blob for
`0x54410000..0x54410020` returns **only**:

* `0x17b74` = `0x54410001` = `ATAG_CORE`
* `0x17b78` = `0x54410009` = `ATAG_CMDLINE`

⇒ **there is no `ATAG_MEM`, no `ATAG_BOOT`, no `ATAG_…` of any other kind** in this
loader. (This refines `E-224`, which read the writer as emitting "only ATAG_CORE and
the terminator": the writer emits **ATAG_CORE + ATAG_CMDLINE + terminator**; the
cmdline entry is conditional on `arg3 != 0` and on the string not being empty.)

### 3.1 The writes, instruction by instruction

```
0x17924  ldr  r0,[pc,#0x248]   ; r0 = 0x54410001  (ATAG_CORE)
0x17928  add  r1, r4, #0x14    ; r1 = atag + 0x14   (cursor, just past ATAG_CORE)
0x17930  str  r4,[r5,#0xc]     ; remember the atag base
0x17934  str  r0,[r4, #4]      ; atag[+4]  = ATAG_CORE
0x17938  mov  r0, #5
0x1793c  str  r0,[r4]          ; atag[+0]  = 5          (size, in 4-byte words)
0x17940  str  r7,[r4, #8]      ; atag[+8]  = 0          (flags)
0x17944  str  r7,[r4, #0xc]    ; atag[+0xc]= 0          (page_size)
0x17948  str  r7,[r4, #0x10]   ; atag[+0x10]=0          (root_size)
0x1794c  str  r1,[r5, #8]      ; cursor = atag + 0x14
--- command line, only if arg3 != 0 and *arg3 != 0 ---
0x17974  ldr  r0,[pc,#0x1fc]   ; r0 = 0x54410009 (ATAG_CMDLINE)
0x17978  str  r0,[r1, #4]      ; cursor[+4] = ATAG_CMDLINE
0x1797c  mov  r0, r8           ; r8 = cmdline string (leading spaces skipped)
0x17980  blx  0x19688          ; r0 = strlen(cmdline)
0x17984  add  r0, r0, #0xd     ; len + 13
0x17988  lsr  r1, r0, #2       ; r1 = (len+13) >> 2     (size in words)
0x1798c  ldr  r0,[r5, #8]      ; r0 = cursor
0x17990  str  r1,[r0], #8      ; *cursor = size; r0 = cursor+8
0x17998  blx  0x19638          ; strcpy(cursor+8, cmdline)  -> writes len+1 bytes (with NUL)
0x1799c  ldr  r0,[r5, #8]      ; r0 = cursor (struct field, not yet updated)
0x179a0  ldr  r1,[r0]          ; r1 = size
0x179a4  add  r0, r0, r1, lsl #2
0x179a8  str  r0,[r5, #8]      ; cursor += size * 4
--- terminator ---
0x179ac  ldr  r0,[r5, #8]      ; cursor
0x179b0  str  r7,[r0, #4]      ; cursor[+4] = 0
0x179b4  str  r7,[r0]          ; cursor[+0] = 0        → {size = 0, tag = 0}
```

Note `0x19638` is **`strcpy`, not `memcpy`**: it overwrites `r2` (`mov r2, r0` at
`0x1963c`) and stops after writing the source's NUL. The cmdline payload therefore
**includes its terminating NUL**.

### 3.2 Byte-exact listing (board values)

With `ATAG = 0x60000800` and the command line this board actually boots with
(§3.3), the list occupies **476 bytes, `0x60000800` … `0x600009DB`**, and is:

```
address      bytes            meaning
-----------  ---------------  ------------------------------------------------
0x60000800   05 00 00 00      ATAG_CORE : size   = 5 words
0x60000804   01 00 41 54      ATAG_CORE : tag    = 0x54410001
0x60000808   00 00 00 00      ATAG_CORE : flags      = 0
0x6000080C   00 00 00 00      ATAG_CORE : page_size  = 0      <-- zero, see §5
0x60000810   00 00 00 00      ATAG_CORE : root_size  = 0
                              ---- ATAG_CORE ends at 0x60000814 (20 bytes) ----
0x60000814   70 00 00 00      ATAG_CMDLINE : size = 112 words (448 bytes)
0x60000818   09 00 41 54      ATAG_CMDLINE : tag  = 0x54410009
0x6000081C   63 6F 6E 73 ...  the command line, 438 bytes, ASCII, no quotes
   ...       ...              (last byte of the text at 0x600009D1)
0x600009D2   00               the NUL written by strcpy
0x600009D3   ??               padding: NOT written by the loader (stale RAM)
                              ---- ATAG_CMDLINE ends at 0x600009D4 ----
0x600009D4   00 00 00 00      ATAG_END : size = 0
0x600009D8   00 00 00 00      ATAG_END : tag  = 0 (ATAG_NONE / end-of-list)
                              ---- list ends at 0x600009DC ----
```

Size arithmetic: `size = (strlen(cmdline) + 13) >> 2` words.
For `len = 438`: `(438+13) >> 2 = 112` words = `448` bytes
`= 8 (header) + 438 (text) + 1 (NUL) + 1 (pad)`.
⇒ `ATAG_CMDLINE` = `0x60000814`…`0x600009D3`, `ATAG_END` at `0x600009D4`.

Two edge notes, both from the bytes:

* The `+13` over-allocates by one word when `len ≡ 3 (mod 4)`; the surplus bytes
  are **not** written and keep whatever was in SDRAM.
* The loader does **not** clear the ATAG region before writing it. Only the words
  it actually stores are defined; the padding byte above is `UNKNOWN`.

### 3.3 The command line that goes into the list

The `CMDLINE:` value is copied to the struct at `+0x30` by `strcpy` (`0x1634c`),
and the flash-boot path then **appends** to that same buffer, in this order:

| order | appended text | instruction | where the text comes from |
|---|---|---|---|
| 1 | ` bootver=` | `0x18fbc` / `0x18fc4` | literal at pool `0x1919c` |
| 2 | the SDK build string | `0x18fc8` / `0x18fd0` | RAM string at `0x6037c75c` (literal at pool `0x18dc0`) — on this board `2013-03-08#2.37` |
| 3 | ` firmware_ver=` | `0x18fd4` / `0x18fdc` | literal at pool `0x191a8` |
| 4 | `1.0.1` | `0x18fe0` / `0x18fe8` | `param + 0x10400`, i.e. the `FIRMWARE_VER:` field |

The **only** other mutation of the command line is the initrd-size rewrite in
`0x17b88` (called from the flash path at `0x1877c`): it finds `initrd=0x` in the
string, and replaces the size field with the last `len-2` characters of a
`"%08X"`-formatted value `((arg + 0x0003FFFF) & ~0xF)`. On this board that turns
the parameter block's `initrd=0x62000000,0x800000` into `initrd=0x62000000,0x0E0000`
— exactly what the live factory boot log shows (§5.2).

The resulting 438-byte string is:

```
console=ttyS1,115200n8n androidboot.console=ttyS1 init=/init initrd=0x62000000,0x0E0000 mtdparts=rk29xxnand:0x00002000@0x00002000(misc),0x00004000@0x00004000(kernel),0x00008000@0x00008000(boot),0x00008000@0x00010000(recovery),0x00078000@0x00018000(backup),0x0003a000@0x00090000(cache),0x00100000@0x000ca000(userdata),0x00002000@0x001ca000(kpanic),0x00080000@0x001cc000(system),-@0x0024c000(user) bootver=2013-03-08#2.37 firmware_ver=1.0.1
```

### 3.4 Anything else written into the ATAG area?

**No.** The only stores into `[r4 …]` (the ATAG base) in `start_linux` are the
twelve listed in §3.1: the five `ATAG_CORE` words, the `ATAG_CMDLINE` header, the
cmdline bytes, the padding that is *not* written, and the two `ATAG_END` words.
There is **no second `ATAG_MEM`-style entry**, no `ATAG_BOOT`, no `ATAG_NONE`
other than the terminator, and nothing else in the region is touched by the
loader.

---

## 4. The three call sites compared

There are **four** branch sites into `start_linux` in the whole binary (ARM sweep,
Thumb sweep, and a raw-literal search for the two entry addresses all agree):

| # | site | form | `r0` (kernel entry) | `r1` (machine) | `r2` (ATAG) | `r3` (cmdline) | what the path is |
|---|---|---|---|---|---|---|---|
| **D** | `0x1891c` | `bl 0x178bc` | `ldr r0,[r4,#0x10]` → **parameter struct `KERNEL_IMG`** = `0x60408000` | `ldrh r1,[r4,#4]` → **`MACHINE`** = 2929 | `ldr r2,[r4,#8]` → **`ATAG`** = `0x60000800` | `add r3,r4,#0x30` → `CMDLINE` | **the flash-boot path** — function `0x187e0`, called from `0x190fc` and `0x02340` with `r0 = 0x6035ba60` (the struct the flash parameter-block parser filled) |
| **B** | `0x17ec4` | `bl 0x178bc` | `ldr r0,[r4,#0xc]` → **a different struct** (a partition/loader descriptor), *not* `KERNEL_IMG` | `ldrh r1,[r5,#4]` → `MACHINE` = 2929 | `ldr r2,[r5,#8]` → `ATAG` | `add r3,r5,#0x30` | recovery / partition-image path — function `0x17df0`, called from `0x18340`; it reads two images out of flash via `0x17a4c` first |
| **C** | `0x183c4` | `bl 0x178bc` | `mov r0, sl` → `sl` was loaded as `ldr sl,[r5,#0x10]` at `0x18274` = **`KERNEL_IMG`** = `0x60408000` | `ldrh r1,[r5,#4]` → `MACHINE` = 2929 | `ldr r2,[r5,#8]` → `ATAG` | `add r3,r5,#0x30` | RKFW `ANDROID!`-item path — function `0x1816c`, called from `0x1872c`; it validates the `KRNLANDROID!` / `ANDROID!` tags (strings at `0x183e4`/`0x183e8`) before booting |
| **W** | `0x17a18` | `b 0x178bc` (tail call) | `ldr r0,[r0,#4]` → `[0x6009a7d0]` | `ldr r1,[r0,#4]` → `[0x6009a7c0]` | `ldr r2,[r0]` → `[0x6009a7bc]` | `ldrne r3,[r3,#0x10]` → `[0x6009a7dc]` or 0 | a wrapper that feeds the *same* globals `start_linux` uses (`0x6009a7bc` = the ATAG-cursor struct) — **no branch anywhere in the binary reaches `0x179d8`**, and neither address appears as a raw literal, so this path is **apparently unreachable** (`UNKNOWN`, but no live caller exists) |

**Do they agree?** On **`r1` and `r2` — yes, all three live sites pass the *same*
values**: the 16-bit `MACHINE` field and the `ATAG` field of the same parameter
struct, at the same struct offsets (`+0x04` and `+0x08`). On **`r0` — no**: site D
and site C pass `KERNEL_IMG`, site B passes a value out of a *different* struct
(`+0x0c` of a partition descriptor). On **`r3`** all three pass the struct's
`CMDLINE` buffer at `+0x30`.

**And the final registers at `bx ip` are identical in all three cases**, because
`start_linux` itself overwrites them: `r0 = 0` (literal), `r1 = arg1`,
`r2 = arg2`, `ip = arg0`. The *only* thing the call site controls is therefore
**where** the kernel is entered and **what** the ATAG pointer and machine id are —
and on the flash path those are `0x60408000`, `0x60000800` and `2929`.

---

## 5. What our kernel must therefore expect at handover

### 5.1 The contract

| item | value | note |
|---|---|---|
| entry address | physical `0x60408000` | the parameter block's `KERNEL_IMG`; matches the live log `837315 Starting kernel...@0x60408000` (`E-225`) |
| `r0` | `0` | plain zero |
| `r1` | `2929` (`0x0B71`) | **16-bit** machine id; note the loader truncates the parameter field to 16 bits (`strh`), so a `MACHINE:` above 65535 would wrap |
| `r2` | `0x60000800` | ATAG base — **use `r2`, do not hard-code it** (§2.2) |
| `r3`–`r7` | **not set by the loader** | `start_linux` restores them from its own frame; whatever they are is undefined for the kernel |
| CPU mode | `msr cpsr_c, #0xd3` at `0x179bc` | SVC (`0x13`), ARM state, **F=1 (FIQ masked), I=0 (IRQ *enabled*)**, **V=0 ⇒ low vectors at `0x00000000`** |
| MMU / caches | `bl 0x159ec` at `0x179b8` | clean+invalidate all caches (`0x1a758`: `mcr p15,0,r0,c7,c5,0` and the CLIDR loop), then `SCTLR.M` and `SCTLR.0x800` cleared (`0x1a8b4`) and `SCTLR.0x1000`, `SCTLR.0x4` cleared (`0x1a840`) ⇒ **MMU off, caches off/clean** at entry |
| ATAG list | at `r2`, 476 bytes | `ATAG_CORE` (5 words) → `ATAG_CMDLINE` (112 words) → `ATAG_END` `{0,0}`; **no `ATAG_MEM`** |

### 5.2 Corroboration from the live device

`research/boot/live/factory-boot-20261109.txt` (capture of `E-225`) contains the
loader’s own lines and the factory kernel’s first print:

```
Boot ver: 2013-03-08#2.37.
start_linux=====159310.
 837315 Starting kernel...@0x60408000.
.[    0.000000] Kernel command line: console=ttyS1,115200n8n androidboot.console=ttyS1 init=/init initrd=0x62000000,0x0E0000 mtdparts=… bootver=2013-03-08#2.37 firmware_ver=1.0.1.
```

`Starting kernel...@0x%x` is this binary’s format string at pool `0x17b50`,
printed by `start_linux` itself (`0x17914`–`0x17918`, with `r2 = r6` = the kernel
entry). The printed address `0x60408000` is the parameter block’s `KERNEL_IMG`, and
the printed command line is **byte-for-byte the string this binary builds**
(§3.3) — including the `initrd=` size rewrite of §3.3, which only this code
performs. ⇒ the flashing loader on this board and `FlashBoot.dec.bin` behave
identically on this path. (`VERIFIED`)

### 5.3 Consequences for our kernel

1. **Parse the ATAG list at `r2`**, with the header `{ u32 size_in_words; u32 tag; }`
   — `size` first, in **words**, not bytes. Stop when `size == 0`
   (the loader writes `{0, 0}`, i.e. size 0 / tag 0, at the end).
2. **`ATAG_CORE.page_size` is `0`** (`0x17944`). A parser that divides or masks by
   `page_size` will misbehave; ours must not rely on it.
3. **There is no `ATAG_MEM`.** RAM size must come from a compiled-in window or
   from our own device tree — not from the tag list. (This is already the
   situation the project has; `E-224` reached the same conclusion.)
4. **`ATAG_CMDLINE` carries the NUL and may be followed by uninitialised padding**
   (1 byte here). The payload is NUL-terminated, so it can be used as a C string.
5. **`r0` carries no information** — no boot-mode / boot-reason. If we ever need to
   distinguish “booted from flash” from “booted from USB”, the loader does not tell
   us in `r0`.
6. **IRQs are enabled and the vectors are still the loader’s** (low vectors at
   `0x00000000`, which in flash-boot mode is still the loader’s own code). Our
   kernel must install its own vector table (or set the high-vectors bit) before
   it can take an interrupt.
7. **The MMU is off and the caches are cold** at entry — the standard ARM Linux
   boot precondition, and what our `bootinfo`/`uart` early code must assume.

---

## 6. Open questions

1. **Which of the three live sites does this board actually use?** The live log
   shows `Starting kernel...@0x60408000`, which is consistent with site **D**
   (and with site C, whose `sl` is also `KERNEL_IMG`). Site **B** would print a
   different entry address, so it is excluded. Whether the board ever reaches
   site **C** (the `ANDROID!` RKFW item) instead of **D** on a normal power-up is
   `UNKNOWN` — the two share the same `r1`/`r2` contract, so the difference does
   not affect this document's conclusion.
2. **The value written into the `initrd=` size field.** The rewrite computes
   `((arg + 0x0003FFFF) & ~0xF)`; the `arg` that the flash path passes
   (`[sp+4]` at `0x18774`) was not traced to its origin, so the *rule* is
   `VERIFIED` but the *number* is only known from the live observation
   (`0x0E0000`).
3. **Is the loader flashed on the board byte-identical to `FlashBoot.dec.bin`?**
   The command line, the `initrd=` rewrite and the `Starting kernel...@0x…`
   banner all match, so the *behaviour* matches; but the two RAM strings the
   loader reads (`0x6037c75c` for the build id, and the `FIRMWARE_VER` field)
   are runtime values that were not read off the device.
4. **The `root=` rewrite.** `0x187fc`/`0x18838` search the command line for
   `root=/dev/nfs` and for `root=` and rewrite the latter to
   `root=/dev/mtdblock%d` (`0x18968`), using the partition indices that
   `0x15bac` parsed out of the command line. This board's command line contains
   no `root=`, so the path is not taken here; the exact index semantics were not
   re-derived.
5. **The unreachable wrapper at `0x179d8`.** It reads the globals
   `0x6009a7bc / 0x6009a7c0 / 0x6009a7d0 / 0x6009a7dc` and tail-calls
   `start_linux` with them, but nothing in the binary branches to it. Whether it
   is dead code or reached by a computed jump from outside the blob is `UNKNOWN`.
6. **The padding byte(s) inside `ATAG_CMDLINE`.** Not written by the loader; their
   content is whatever was in SDRAM. `UNKNOWN`.
7. **`ATAG_MEM`**: the loader never emits it, so whether some *other* bootloader
   (e.g. one supplied over USB) would emit it remains open — but for this binary
   the answer is settled: **no**.

---

## 7. Proposed evidence-IDs

*Not added to `research/EVIDENCE-INDEX.md` — proposed only.*

| proposed ID | claim | confidence | source |
|---|---|---|---|
| **`E-227`** | **The flash-path handover contract: `r0 = 0`, `r1 = 2929` (`0x0B71`), `r2 = 0x60000800`, kernel entered at `0x60408000`.** `r0` is a literal zero (`mov r0,#0`, `0x179cc`) — not a boot-mode or boot-reason value; `r1` is the parameter block's `MACHINE:` field, truncated to 16 bits by the loader's `strh` and *not* by `MACHINE_ID: 007`; `r2` is the parameter block's `ATAG:` field, passed through with no masking (a different `ATAG:` would move the list — the kernel must trust `r2`, not `0x60000800`); the entry address is the parameter block's `KERNEL_IMG`. The CPU is left in SVC with **IRQ enabled and low vectors still pointing at the loader's own code**, MMU off and caches clean. | `VERIFIED` (every value traced from the parameter block's own field to the instruction that sets the register) | `/tmp/loader-out/FlashBoot.dec.bin` `0x15f20`–`0x16380` (tag parser), `0x16664` (flash parameter driver), `0x187e0`/`0x1891c` (flash boot), `0x178bc`–`0x179d4` (`start_linux`); this file |
| **`E-228`** | **The ATAG list the loader writes is exactly three entries and contains no `ATAG_MEM`.** `ATAG_CORE {size=5 words, tag=0x54410001, flags=0, page_size=0, root_size=0}` at `0x60000800`; `ATAG_CMDLINE {size=(strlen+13)>>2 words, tag=0x54410009, <text+NUL>}` at `0x60000814`; `ATAG_END {0,0}` at `0x600009D4`; the list occupies 476 bytes. The payload is written with `strcpy`, so it **includes the NUL**, and the size field over-allocates by one word when `len ≡ 3 (mod 4)`, leaving uninitialised padding. A whole-blob scan finds only **two** ATAG tag constants (`0x54410001`, `0x54410009`) — no `ATAG_MEM`, no `ATAG_BOOT`. | `VERIFIED` (instructions + a literal-pool scan of the entire blob) | as above, §3 |
| **`E-229`** | **There are four branch sites into `start_linux`, not three, and only one of them is the flash-boot path.** Sites `0x17ec4`, `0x183c4`, `0x1891c` (`bl`) and `0x17a18` (tail-call `b` from a wrapper at `0x179d8` that **no branch reaches**). All three live sites pass the **same** `r1` (`MACHINE`) and `r2` (`ATAG`) from the same struct offsets `+0x04`/`+0x08`; they differ only in where the **kernel entry** comes from — `KERNEL_IMG` at sites `0x183c4` and `0x1891c`, but a *different* struct's `+0x0c` at site `0x17ec4` (a partition/recovery path). The flash-boot path is site **`0x1891c`**, in the function at `0x187e0` that is called with `r0 = 0x6035ba60`, the struct the flash parameter-block parser fills. | `VERIFIED` (exhaustive ARM + Thumb branch census and a raw-literal search for both entry addresses) | as above, §4 |
| **`E-230`** | **The loader rewrites the `initrd=` size inside the command line before building the ATAG list**, and this is what turns the parameter block's `initrd=0x62000000,0x800000` into the `initrd=0x62000000,0x0E0000` the live factory boot shows (`0x17b88`: finds `initrd=0x`, replaces the size field with the last `len-2` characters of a `"%08X"`-formatted `((arg + 0x0003FFFF) & ~0xF)`). The command line the loader hands the kernel is therefore **not** the parameter block's `CMDLINE:` verbatim — it is that string plus ` bootver=<SDK id>` and ` firmware_ver=<FIRMWARE_VER>`. | `VERIFIED` (the rewriting code) / `VERIFIED` (the resulting string, matched against the live capture) / `UNKNOWN` (the numeric argument's origin in the flash path) | `0x17b88`–`0x17c38`; `research/boot/live/factory-boot-20261109.txt`; `research/device/probes/device-parameter.bin` |
