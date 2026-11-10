# What `rkflashtool b` actually does to this board — `RESETDEVICE` in the factory bootloader

**Date:** 2026-11-10 · **Board:** teXet TB-176FL (Rockchip RK2906 / RK2918-class,
Cortex-A8) · **Subject:** the `b` verb of `rkflashtool` 6.1, i.e. USB command
`RESETDEVICE` `0x000006ff`.

**Object.** `~/backups/2026-11-09-images-and-captures/loader-out/FlashBoot.dec.bin`
— the decrypted **factory bootloader**, SHA-256
`02efef9d2a348eb55156013b9a8fb75fe1b9257162ab54feec785638b82264c1`, 111 104 bytes.
The blob is flat, so **every address in this document is a file offset in it**
(file offset == load address in the loader's own address space). The host side of
the verb is already documented in `research/boot/tools/RKFLASHTOOL-VERBS.md` §2.1.

**Method.** Offline disassembly only — capstone 5.0.7 (ARM, little-endian),
`skipdata` on, plus small helpers for literal-pool resolution, PC-relative
references and branch census. Scratch tooling under `/tmp/reset-verb/`; nothing
was written into the repository except this note.

**No hardware was touched.** No `rkflashtool` command, no USB command, no UART
read, no enumeration, no flash write of any kind. The device was not disturbed.
This is a static read of a blob that is already on disk.

**Labels.** `VERIFIED` = read directly out of the instruction bytes (or
reproduced by computation over them) · `CORROBORATED` = confirmed by a second,
independent source (a live capture or another blob) · `INFERRED` = follows from
the bytes but needs one premise that is not verified here · `HYPOTHESIS` =
plausible, not proven · `UNKNOWN` = the bytes do not decide it.

---

## 0. The short answer

1. `RESETDEVICE` is handled by the **factory bootloader** at file `0x2600`,
   reached from the USB dispatcher (`0x2ad0`) through the arm
   `cmp r0,#0xff` / `beq 0x2c40` at `0x2bb4`–`0x2bb8`.
2. The one-byte flag (`cmd[16]`) is **normalised and then dispatched**: flag `0`
   becomes `0xff`; the four cases are `0xff` → **SoC reset**, `1` → a
   vendor "boot from the `user` partition" path, `2` → **drop `PWR_HLD`**,
   everything else → back into the USB event loop.
3. **The decisive fact:** the loader **overwrites** its always-on boot-reason word
   at physical `0x20038000` on *every* start-up (`0x18d40` writes `1`,
   `0x18c24` writes `0xC3524200 | code`). The magic `0x1888AAFF` therefore
   **never survives a loader start-up**, so a warm reset can no longer re-enter
   RockUsb through that route.
4. Consequently the **only** thing left that can steer a warm reset into
   RockUsb is the **recovery key** — `GPIO4_A0`, a floating pad, sampled
   100 times with a 5 µs gap, once early and once late in the loader's start-up.
5. `rkflashtool b` therefore **writes no flash byte** and **loads no image**; it
   resets the SoC and lets the loader's own start-up decide. On the flash-boot
   path the loader reads the **`boot`** partition, verifies the image's own
   SHA-1 and jumps to `0x60408000` — printing `SHA ERROR!` and aborting with
   −3 if the digest does not match.

---

## 1. Where `0x000006ff` is handled

### 1.1 The dispatcher selects on `cmd[15]`

The 31-byte command frame is the one described in
`research/boot/tools/RKFLASHTOOL-VERBS.md` §4.1. For `0x000006ff` the
big-endian command id occupies `cmd[12..15] = 00 00 06 ff`, so
**`cmd[15] = 0xff`**.

The factory loader's dispatcher is at file `0x2ad0` (the same shape as the one
in `research/boot/EXEC-SDRAM-HANDOVER.md` §4). Its tail arms:

```
0x002bb4  cmp      r0, #0xff
0x002bb8  beq      #0x2c40
0x002bbc  mov      r1, #0            ; default arm: status = 1 (error)
0x002bc0  mov      r0, #1
```

`0x2c40` is the tail-call trampoline for the `0xff` arm:

```
0x002c40  pop      {r4, r5, r6, lr}
0x002c44  b        #0x2600
```

**⇒ the `RESETDEVICE` handler is the function at file `0x2600`–`0x2638`.**

The command passes the tag check at `0x2c7c` unchanged: the four magic bytes
must be `"USBC"` (`0x2c88`), `cmd[13] < 4` (`0x2c94`; here `cmd[13] = 0`) and
`cmd[14] ≤ 0x10` (`0x2ca0`; here `cmd[14] = 0x06`).

### 1.2 The handler itself

```
0x002600  push     {r4, lr}
0x002604  mov      r0, #0
0x002608  ldr      r4, [pc, #0x848]     ; pool 0x2e58 = 0x6009a940 (command buffer)
0x00260c  ldr      r1, [r4, #8]         ; r1 = cmd[8..11] (the length the response covers)
0x002610  bl       #0x2420              ; build the 13-byte response header, status 0
0x002614  bl       #0x23e0              ; send it
0x002618  mov      r0, #0xa
0x00261c  bl       #0xc2c               ; 10 ms sleep
0x002620  ldrb     r0, [r4, #0x10]      ; *** r0 = cmd[16] = the reset flag ***
0x002624  ldr      r1, [pc, #0x820]     ; pool 0x2e4c = 0x6009a430 (USB state struct)
0x002628  cmp      r0, #0
0x00262c  strb     r0, [r1, #2]         ; *** state[2] = the flag ***
0x002630  moveq    r0, #0xff
0x002634  strbeq   r0, [r1, #2]         ; *** flag 0 is normalised to 0xff ***
0x002638  pop      {r4, pc}
```

So the handler does exactly three things: **answer the USB command** (status
byte 0), **sleep 10 ms**, and **park the flag in `state[2]`** at RAM
`0x6009a432`. It writes nothing else — no flash, no parameter block, no image.

`0xc2c` is `msleep(n)`: it calls `0xbc4` (the tick-polling delay) `n` times with
the constant `0x3e8` = 1000, and `0xbc4` is `udelay(n)`. `0x90c` is the tick
source (a free-running counter at `0x2003a004`, converted by
`((~count) × 5) / 12`). ⇒ **one tick = one microsecond**, `udelay(5)` = 5 µs.

### 1.3 Where `state[2]` is read

`state[2]` has exactly **two** readers in the blob:

* `0x6009a432` as a literal appears at file `0x2398` and `0x18e3c`;
* `0x2398` is read by the USB event loop at `0x2294`:

```
0x002294  ldr      r1, [pc, #0xfc]      ; 0x6009a432
0x002298  ldrb     r0, [r1]             ; r0 = state[2]
0x00229c  cmp      r0, #1
0x0022a0  beq      #0x2374              ; flag 1
0x0022a4  cmp      r0, #2
0x0022a8  beq      #0x2384              ; flag 2
0x0022ac  cmp      r0, #0xff
0x0022b0  strbeq   r6, [r1]             ; clear state[2] (r6 == 0)
0x0022b4  bleq     #0xd90               ; flag 0xff -> SoC reset
0x0022b8  b        #0x238c              ; anything else
```

`r6` is `0` for the whole function: the loop body starts at `0x1c50` with
`mov r4,#0` (`0x1c54`) and `mov r6,r4` (`0x1c60`), and `r6` is never written
again before `0x22b0` (`0x1cac`, `0x1ce0`, `0x1cf8`, `0x1d98`, `0x1fa8`,
`0x2010`, `0x2070`, `0x20ac`, `0x2148`, `0x2184` all *read* it as zero).

* `0x18e3c` is `0x6009a432` too, and it is **written to zero** at `0x18ce8`
  during loader start-up — i.e. the flag is cleared on every boot.

---

## 2. What the reset flag selects

| `cmd[16]` | `state[2]` | taken at | what happens | label |
|---|---|---|---|---|
| `0` (the default — `rkflashtool b` with no argument) | **`0xff`** (normalised at `0x2630`/`0x2634`) | `0x22b4` → `bl 0xd90` | **SoC reset**, then (if the reset returns) `0x18bcc` → `0x1c80` | VERIFIED |
| `1` | `1` | `0x22a0` → `beq 0x2374` | clear `state[2]`, **leave the USB event loop** (`pop {r3,r4,r5,r6,r7,r8,sb,sl,fp,lr}` at `0x237c`) → `b 0x18c30` | VERIFIED |
| `2` | `2` | `0x22a8` → `beq 0x2384` | clear `state[2]`, `bl 0x1108`, then `0x18bcc` → `0x1c80` | VERIFIED |
| `3`…`0xfe` | as sent | `0x22b8` → `b 0x238c` | `0x18bcc` → `0x1c80` (stay in the USB loop) | VERIFIED |

### 2.1 Flag `0` / `0xff` — the SoC reset (`0xd90`)

```
0x000d90  ldr      r0, [pc, #0x3a0]     ; pool 0x1138 = 0x10180804
0x000d98  mov      r4, #0x20000000
0x000d9c  ldr      r1, [r0]
0x000da0  orr      r1, r1, #2
0x000da4  str      r1, [r0]             ; set bit 1 of the word at 0x10180804
0x000da8  bl       #0x1154              ; disable IRQ/FIQ
0x000dac  bl       #0xcf8               ; clock-gate dance on GRF+0x70
0x000db0  bl       #0xd78               ; NAND/flash shutdown (0xbbd8, 0x85d8)
0x000db4  bl       #0x159ec
0x000db8  ldr      r0, [r4, #0x10]      ; GRF+0x10
0x000dbc  bic      r0, r0, #3
0x000dc0  str      r0, [r4, #0x10]
0x000dc4  mov      r0, #0xa
0x000dc8  bl       #0xc00
0x000dcc  bl       #0xd50               ; *** the reset itself ***
0x000dd0  ldr      r1, [pc, #0x364]     ; 0x6009a444 (state + 0x14)
0x000dd8  str      r0, [r1, #0x10]      ; state[0x14] = 0x30
0x000de8  mov      r0, #0
0x000dec  bx       r0
```

and `0xd50`:

```
0x000d50  ldr      r0, [pc, #0x3d8]     ; pool 0x1130 = 0x20008000 (GRF, per E-223/E-241)
0x000d54  ldr      r1, [r0, #0xc0]      ; GRF+0xc0
0x000d58  bic      r1, r1, #0x200000
0x000d5c  str      r1, [r0, #0xc0]
0x000d60  mov      r1, #0x15000000
0x000d68  str      r0, [r1]             ; [0x15000000] = 0
0x000d6c  mov      r1, #0x10000000
0x000d70  str      r0, [r1]             ; [0x10000000] = 0
```

So flag `0`/`0xff` performs a **warm SoC reset** — it does *not* load an image,
does *not* touch the parameter block and does *not* write flash. The identity of
the two reset registers (`0x15000000`, `0x10000000`) is `UNKNOWN` from the blob
alone; the behaviour (a reset, after the NAND is shut down cleanly) is
`VERIFIED`.

**No flash write is reachable from here.** A call-graph walk over every direct
`bl` target, starting from the reset path (`0xd90`, `0xd78`, `0xbbd8`, `0x85d8`,
`0x159ec`, `0xcf8`, `0xd50`, `0x1154`, `0xc00`), reaches 43 functions and
**none** of them is the flash write slot (`0x149c`, the `+0x1c` entry of the
runtime device table), the write handlers (`0x25b0`, `0x263c`), the erase
handler (`0x2888`) or the USB bulk-OUT write phase (`0x2dc4`). The only
theoretical hole is an indirect call through the runtime device table, which
is the flash driver's own entry point and is not used from this path
(`VERIFIED` for the walk; the caveat is `INFERRED`).

### 2.2 Flag `1` — the vendor "boot from the `user` partition" path

`0x2374` clears `state[2]`, **pops the whole USB event-loop frame** and branches
to `0x18c30`:

```
0x018c30  ldr      r0, [pc, #0x1d4]     ; pool 0x18e0c = 0x6009a7b8
0x018c34  push     {r4, lr}
0x018c38  ldr      r4, [pc, #0x1c8]     ; pool 0x18e10 = 0x6035ba60 (the parameter struct)
0x018c3c  ldr      r0, [r0]
0x018c44  bl       #0x16438             ; read the parameter block out of flash
0x018c48  cmp      r0, #0
0x018c4c  popne    {r4, pc}             ; bail out if it cannot be read
...
0x018c68  bl       #0x16664             ; parse the "TAG: value" lines
0x018c6c  ldr      r0, [pc, #0x1a8]     ; pool 0x18e14 = "user"
0x018c74  bl       #0x15a94             ; partition lookup by name
0x018c78  cmp      r0, #0
0x018c7c  pople    {r4, pc}             ; no such partition -> return
...
0x018ca0  add      r0, pc, #0x17c       ; pool 0x18e24 = "UserPartOffset = 0x%x\n"
0x018ca4  blx      #0x19254             ; printf
0x018cb0  b        #0x142e0             ; and off into the vendor path
```

`0x142e0` is a long vendor routine (it also sets bit 1 of the word at
`0x10180804`, like the reset path does, and ends up in a wait loop that calls
`0x1108`). **Flag `1` is therefore not "reboot" in any sense the mission
wants** — it is a vendor partition-boot path that never returns to the USB
loop. `VERIFIED` for the code path; `UNKNOWN` for what it ultimately boots.

### 2.3 Flag `2` — drop `PWR_HLD`

`0x2384` clears `state[2]` and calls `0x1108`:

```
0x001108  ldr      r0, [pc, #0x30]      ; pool 0x1140 = 0x2003c000 (GPIO4)
0x00110c  ldr      r1, [r0]             ; GPIO4 SWPORT_DR
0x001110  bic      r1, r1, #0x10        ; clear bit 4
0x001114  str      r1, [r0]
0x001118  ldr      r1, [r0, #4]         ; GPIO4 SWPORT_DDR
0x00111c  orr      r1, r1, #0x10        ; bit 4 = output
0x001120  str      r1, [r0, #4]
```

⇒ **`GPIO4_A4` is switched to an output and driven low.** `E-254` identifies
`GPIO4_A4` as the loader's power-hold line (the same call at `0x1911c` drops it
at the RockUsb hand-over). So flag `2` is effectively a **"let go of the power
hold"** verb — `VERIFIED` for the register write, `INFERRED` for "the book
powers down", `CORROBORATED` for the pad's identity via `E-254`.

### 2.4 So: which flag does what the mission wants?

**None of them boots a kernel.** Flag `0` is the closest: it restarts the SoC
and lets the loader's *own* start-up decide. That is the whole of it.

---

## 3. DECISIVE — the always-on boot-reason word does **not** survive

This is the question that decides whether `rkflashtool b` can boot our kernel
hands-free, so it is worth quoting the bytes.

### 3.1 The word and its accessors

```
0x000c6c  ldr      r0, [pc, #0x4b4]     ; pool 0x1128 = 0x20038000
0x000c70  ldr      r0, [r0]             ; read the word
0x000c74  bx       lr

0x000c78  ldr      r1, [pc, #0x4a8]     ; pool 0x1128 = 0x20038000
0x000c7c  ldr      r2, [r1]
0x000c80  cmp      r2, r0
0x000c84  movne    r2, #0
0x000c88  strne    r2, [r1, #8]         ; if the value changed, clear 0x20038008
0x000c8c  strne    r0, [r1]             ; *** write the new value ***
0x000c90  bx       lr
```

One physical word, `0x20038000`, read by `0xc6c` and written by `0xc78`
(**VERIFIED**). The write only happens if the value actually changes — the
`movne`/`strne` pair.

### 3.2 The "Loader flag is ture" path overwrites it

```
0x018d1c  bl       #0xc6c               ; read 0x20038000
0x018d20  ldr      r1, [pc, #0x12c]     ; pool 0x18e54 = 0x1888aaff
0x018d24  mov      sb, #2
0x018d28  cmp      r0, r1
0x018d2c  bne      #0x18d44
0x018d30  add      r0, pc, #0x120       ; pool 0x18e58 = "Loader flag is ture\n"
0x018d34  blx      #0x19254             ; printf
0x018d38  str      sb, [r4, #0x10]      ; boot flag = 2  -> RockUsb
0x018d3c  mov      r0, #1
0x018d40  bl       #0xc78               ; *** write 1 into 0x20038000 ***
```

**The loader consumes the magic.** The moment it sees `0x1888AAFF` it
**overwrites the word with `1`** — the magic is gone (`VERIFIED`).

### 3.3 The boot-mode-code path overwrites it again

```
0x018c00  push     {r4, lr}
0x018c04  bl       #0xc6c               ; read 0x20038000
0x018c08  ldr      r2, [pc, #0x1f0]     ; pool 0x18e00 = 0x5242c300
0x018c0c  bic      r1, r0, #0xff
0x018c10  mov      r4, #0
0x018c14  cmp      r1, r2
0x018c18  andeq    r4, r0, #0xff        ; code = the low byte
0x018c1c  ldr      r0, [pc, #0x1e0]     ; pool 0x18e04 = 0xc3524200
0x018c20  orr      r0, r0, r4
0x018c24  bl       #0xc78               ; *** write 0xc3524200 | code ***
0x018c28  mov      r0, r4
0x018c2c  pop      {r4, pc}
```

This runs on **every** loader start-up, whatever the word was. After it, the
word at `0x20038000` is `0xC3524200` (or `0xC3524200 | code`). On the next
start-up:

* `0x18d28` compares the word with `0x1888AAFF` → **not equal** → *"Loader flag
  is ture"* is **not** printed and the loader does **not** force RockUsb;
* `0x18c14` compares `word & 0xFFFFFF00` with `0x5242C300` → `0xC3524200` does
  not match → code `0` → the word is rewritten to `0xC3524200` and stays there.

**⇒ the word never survives a loader start-up. A warm reset cannot re-enter
RockUsb through the loader-flag route.** (`VERIFIED` for the code;
`INFERRED` for "a warm reset therefore takes the normal start-up", which needs
the premise that the loader is what runs after the reset — see §3.4.)

### 3.4 What the loader does *not* touch

The two registers the factory kernel writes when it hands over to the loader
are **absent from the blob**:

| register | in the blob? | how checked |
|---|---|---|
| `0xFED000DC` (the CRU boot-mode field, `E-205`) | **no occurrence** | exhaustive u32 scan of all 111 104 bytes |
| `0xFEF031CC` (the always-on boot-reason alias, `E-205`/`E-254`) | **no occurrence** | same |
| `0x200000DC`, `0x200080DC` (the physical CRU/GRF variants) | **no occurrence** | same |

**⇒ the loader neither reads nor writes the ROM's boot-mode register.** So the
value `6` that the factory kernel put there (`E-205`) survives a warm reset,
and whether the **ROM** then re-enters its own USB-boot path is a question the
loader blob cannot answer (`UNKNOWN` — it is a ROM question). What the blob
*does* settle is that **if the flash loader runs, it will not choose RockUsb
by itself** — the word that used to tell it to is gone.

---

## 4. The flash-boot path: the SHA-1 check and the partition

### 4.1 Which partition

`flash_boot` is at file `0x187e0`:

```
0x0187e0  push     {r4, r5, r6, r7, lr}
0x0187f4  add      r1, pc, #0x150       ; pool 0x1894c = "root=/dev/nfs"
0x0187f8  add      r0, r0, #8           ; the buffer at param+8
0x0187fc  blx      #0x195b8             ; strstr(param+8, "root=/dev/nfs")
0x018800  cmp      r0, #0
0x018804  add      r5, r4, #0x10000
0x018808  bne      #0x188ec             ; -> skip boot/recovery, load "kernel" only
0x01880c  ldr      r7, [pc, #0x148]     ; pool 0x1895c = 0x6009a814 (a global flag)
0x018810  ldr      r0, [r7]
0x018814  cmp      r0, #0
0x018818  beq      #0x188b4             ; flag clear -> try "boot" first
...
0x018894  ldr      r2, [r4, #0x24]
0x01889c  ldr      r1, [r5, #0x3f0]     ; *** the "recovery" partition index ***
0x0188a4  bl       #0x186dc             ; load_partition("recovery")
0x0188a8  cmp      r0, #0
0x0188ac  bne      #0x18920             ; failed -> error out, no jump
0x0188b4  ldr      r2, [r4, #0x24]
0x0188bc  ldr      r1, [r5, #0x3ec]     ; *** the "boot" partition index ***
0x0188c4  bl       #0x186dc             ; load_partition("boot")
0x0188c8  cmp      r0, #0
0x0188cc  beq      #0x188ec             ; nothing usable -> try "kernel"
0x0188d0  mov      r0, #1
0x0188dc  str      r0, [r7]             ; set the "recover" flag
0x0188e0  ldr      r0, [pc, #-0x798]
0x0188e4  bl       #0x16b44             ; re-parse mtdparts
0x0188e8  b        #0x18894             ; -> load "recovery"
0x0188ec  ldr      r2, [r4, #0x10]
0x0188f4  ldr      r1, [r5, #0x3e8]     ; *** the "kernel" partition index ***
0x0188fc  bl       #0x186dc             ; load_partition("kernel")
0x018900  cmp      r0, #0
0x018904  bne      #0x18920             ; failed -> error out, no jump
...
0x018918  ldr      r0, [r4, #0x10]      ; param+0x10 = KERNEL_IMG
0x01891c  bl       #0x178bc             ; start_linux(KERNEL_IMG, MACHINE, ATAG, CMDLINE)
```

**⇒ the order is `boot` → `recovery` → `kernel`** (`VERIFIED`). The partition
indices are resolved **by name** out of the `mtdparts=` string
(`research/boot/flash-path/KERNEL-LOAD-FROM-NAND.md` rows 2–4): `boot` at
`param+0x3ec`, `recovery` at `param+0x3f0`, `kernel` at `param+0x3e8`.

**Our image is in `boot`**, and `boot` is the partition the loader tries
**first** — so on the flash-boot path the loader will read **our** image, not
the `kernel` partition (`VERIFIED`).

A note on the return convention, which is easy to misread: `load_partition`
**does not return on success** — the Android path jumps into the kernel
(`0x17ec4 bl 0x178bc`, `start_linux`, which ends in `bx ip` at `0x179d4`).
So a **zero** return means "nothing usable here, try the next partition", and a
**non-zero** return means "a real error" (e.g. the SHA-1 failure of §4.3), which
sets the "recover" flag and makes the loader fall back to `recovery`.

### 4.2 What is checked

The Android boot image carries its own SHA-1 in `id[8]` at header+`0x240`. The
loader recomputes it and compares:

```
0x017c3c  push     {r4, r5, lr}        ; the checker
...
0x017d30  add      r2, r4, r0, lsl #2
0x017d34  ldr      r3, [r1, r0, lsl #2] ; the computed digest, 8 u32 at sp+0x60
0x017d38  ldr      r2, [r2, #0x240]    ; the image's own id[8]
0x017d3c  cmp      r2, r3
0x017d40  movne    r0, #0
0x017d44  bne      #0x17d58            ; mismatch -> return 0
0x017d48  add      r0, r0, #1
0x017d4c  cmp      r0, #8
0x017d50  movge    r0, #1              ; all 8 u32 matched -> 1
0x017d54  blt      #0x17d30
```

The call site is inside the Android-image loader `0x17df0`–`0x17edc`:

```
0x017e9c  bl       #0x17b88             ; load the ramdisk
0x017ea4  bl       #0x17c3c             ; *** verify the SHA-1 ***
0x017ea8  cmp      r0, #0
0x017eac  beq      #0x17ed0             ; mismatch -> "SHA ERROR!"
```

The recipe is the one in `E-230` (`sha1(kernel ‖ kernel_size ‖ ramdisk ‖
ramdisk_size ‖ second_size ‖ tags_addr ‖ page_size ‖ header[0x28..0x240])`) and
was reproduced bit-exactly over the live `boot` dump by
`research/boot/flash-path/KERNEL-LOAD-FROM-NAND.md` §4.2.

### 4.3 What it prints, and which branch it takes, on failure

```
0x017ed0  add      r0, pc, #0x268       ; pool 0x18140 = "SHA ERROR!\n"
0x017ed4  blx      #0x19254             ; printf on the loader's console
0x017ed8  mov      r0, #3
0x017edc  pop      {r4, r5, r6, r7, r8, sb, sl, pc}   ; return -3
```

**⇒ on a digest mismatch the loader prints the single line `SHA ERROR!` on the
UART and returns −3** (`VERIFIED`). The caller sees a non-zero return from
`load_partition("boot")` at `0x188c8`, so the `beq 0x188ec` is **not** taken:
the loader sets the "recover" flag (`0x188d0`–`0x188dc`), re-parses `mtdparts`
(`0x188e4`) and **falls back to the `recovery` partition** (`0x188e8` →
`0x18894`). If `recovery` also fails, `0x188ac` → `0x18920` → `flash_boot`
returns an error and **no kernel is entered** (`VERIFIED`).

Practical consequence for the mission: a SHA-1 failure is *loud* (one UART
line) and *recoverable in the wrong direction* — the board would go on to try
the **factory `recovery` image**, not ours.

---

## 5. Everything else that decides RockUsb vs flash-boot

| what | where | effect | label |
|---|---|---|---|
| the always-on word `0x1888AAFF` | `0x18d1c`–`0x18d40` | prints *"Loader flag is ture"*, sets the boot flag to 2 → RockUsb — **and overwrites the word with `1`** | VERIFIED |
| the boot-mode code (low byte of `0x5242C300 | code`) | `0x18c00`–`0x18c2c`, table at `0x18d68` | code **1** → *"Set g_BootRockusb=TRUE"*, boot flag 2 → RockUsb (`0x18d70` → `0x18d8c`); code 3 → *"Set bootNorecovery=TRUE"*; code 4 → same plus `r7 = 1`; code 6 → *"recovery_key=%d"*; code 7 → *" recovery_key=%d"*; codes 0, 2, 5, ≥8 → normal | VERIFIED |
| the recovery key (`GPIO4_A0`) | `0x18f28` (early, silent) and `0x19008` → `0xa50` (late, prints *"RECOVERY key is pressed"*) | sets the boot flag to 1 → RockUsb at `0x19050`–`0x19058` | VERIFIED |
| the "recover" flag | `0x188dc`, read at `0x18814` | forces the `recovery` partition to be tried first | VERIFIED |
| the runtime string | `0x187f4`–`0x18808` | the loader searches the buffer at `param+8` for the literal **`"root=/dev/nfs"`**; a match makes it skip `boot`/`recovery` and load **`kernel`** only. *What that buffer is at that moment is `UNKNOWN` — on this board `param+8` holds the ATAG block address `0x60000800` (`E-022`)* | VERIFIED (the search, the literal, the branch) / UNKNOWN (the intent) |
| the parameter block's `RECOVER_KEY:` list | `0x161b4`–`0x161c8` builds the table at `0x6035b9a0`, count at `0x6009a7b4`; scanned at `0xa50` | appends *"recovery_key=%d"* to the cmdline; **empty on this board** (the factory block has no `RECOVER_KEY` line) | VERIFIED |
| `0xC3524200 | code` written back at `0x18c24` | the word is *consumed*; on the next start the code is 0 | VERIFIED |

The decision point where the boot flag is honoured:

```
0x019050  ldr      r0, [r4, #0x10]
0x019054  cmp      r0, #0
0x019058  bne      #0x19100             ; *** any non-zero boot flag -> RockUsb ***
0x019100  add      r0, pc, #0xf8        ; pool 0x19200 = "Start RockUsb...\n"
```

and the normal path continues at `0x1905c` → the `boot` partition of §4.

---

## 6. The recovery key: when, how long, what it touches

### 6.1 Where in the start-up order the key is checked

The loader's start-up function is `0x18cb4`–`0x19120`. In order:

| file offset | what happens | note |
|---|---|---|
| — | DDR init, OTP read, banner (`"Loader DDR Init Version 2.06"`, `"BUILD====="`, `"OtpBlk"`, `"wav ="`) | before `0x18cb4`; this is the loader's own early boot code |
| `0x18c00`–`0x18d40` | the always-on word is read; *"Loader flag is ture"* → RockUsb; **the word is overwritten** | §3 |
| `0x18d58`–`0x18d8c` | boot-mode code → jump table at `0x18d68` | §5 |
| **`0x18ee4`** | **`bl 0x12b4` — the USB controller is initialised** (`0x12b4` walks a table of two USB-controller descriptors and calls each one's init) | **the USB stack is already up when the pad is sampled** |
| `0x18ef8`–`0x18f14` | `0xec0`, `0x85d8`, `0x13874`, `0x18b18`, then `printf("Boot ver: %s\n")` | |
| **`0x18f28`** | **`bl 0x9c4` — the first (silent) key check** | **before the parameter block is read** |
| `0x18f40`–`0x18f50` | two `memset`s (the key table, then a 0x20400-byte parameter buffer) | |
| **`0x18f5c`** | **`bl 0x16438` — read the parameter block out of flash** (eight copies **0x400 sectors** apart, then `0x163c8` to validate) | `E-250`'s "the check runs before the parameter block is parsed" is **confirmed** |
| `0x18fa4`–`0x18ff0` | `0x16540` + `0x16664` — parse the `TAG: value` lines into the parameter struct, append to `CMDLINE` | |
| `0x18ff4`–`0x19008` | `bl 0xa50` — the **second (loud) key check**; prints *"RECOVERY key is pressed"*; then scans the (empty) combination-key table | |
| `0x19050` | the boot flag is honoured → RockUsb, or the normal path continues to `0x1905c` | |

**⇒ the key is sampled after the DDR init and after the USB enumeration, and
before the parameter block is read** (`VERIFIED`).

### 6.2 The pin, the polarity, and the sampling window

The pin descriptor lives in RAM at `0x6035b960` and is built by `0xadc`:

```
0x000adc  ldr      r0, [pc, #0x88]      ; 0x6035b960
0x000ae8  blx      #0x19856             ; memset(desc, 0, 32)
0x000af8  strb     r0, [r1]             ; desc[0x00] = 0        (enabled)
0x000afc  str      r0, [r1, #8]         ; desc[0x08] = 0        (pin index 0)
0x000b00  str      r2, [r1, #4]         ; desc[0x04] = 4        (GPIO port 4)
0x000b04  str      r0, [r1, #0xc]       ; desc[0x0c] = 0        (expected level 0 = active low)
0x000b08  ldr      r0, [pc, #0x58]      ; pool 0xb68 = 0x2003e000 (GPIO6)
0x000b18  ldr      r0, [r0, #0x50]      ; GPIO6 EXT_PORT
0x000b20  ubfx     r0, r0, #0x1c, #3    ; bits 30:28
0x000b24  cmp      r0, #1
0x000b2c  cmpne    r0, #2
0x000b30  bne      #0xb44
0x000b34  mov      r0, #3               ; alt variant: GPIO3, pin 0x14
0x000b38  str      r0, [r1, #4]
0x000b40  str      r0, [r1, #8]         ; desc[0x08] = 0x14
0x000b44  add      r0, r1, #4
0x000b4c  b        #0x940               ; -> fill in the per-port register pointers
```

`0x940` dispatches on `desc[0x04]` (the port number) to a table of GPIO bases
(`0xb50`–`0xb68`: GPIO0 `0x20034000`, GPIO1 `0x20080000`, GPIO2 `0x20084000`,
GPIO3 `0x20088000`, **GPIO4 `0x2003c000`**, GPIO5 `0x2008c000`, GPIO6
`0x2003e000`) and `0x9a0` records the register pointers:

```
0x0009a4  add      r2, r1, #0x50        ; EXT_PORT  (base + 0x50) = 0x2003c050
0x0009a8  str      r2, [r0, #0xc]
0x0009ac  add      r2, r1, #4          ; SWPORT_DDR (base + 0x04) = 0x2003c004
0x0009b0  stm      r3, {r1, r2}        ; SWPORT_DR  (base + 0x00) = 0x2003c000
0x0009b4  add      r1, r1, #0x48       ; PULL       (base + 0x48) = 0x2003c048
0x0009b8  str      r1, [r0, #0x18]
```

So the descriptor is: **port 4, pin 0 = `GPIO4_A0`**, level register
`0x2003C050`, **expected level 0 (active low)** — exactly `E-250`.

The sampling itself is `0x9c4`–`0xa4c`:

```
0x0009dc  ldr      r0, [r4, #0x14]      ; SWPORT_DDR (0x2003c004)
0x0009ec  bic      r2, r2, r1, lsl r3  ; *** clear the pin's direction bit -> INPUT ***
0x0009f0  str      r2, [r0]
0x0009f4  ldr      r0, [r4, #0x18]      ; PULL (0x2003c048)
0x000a00  orr      r1, r2, r1, lsl r3  ; *** set the pin's pull bit ***
0x000a04  str      r1, [r0]
0x000a08  mov      r5, #0               ; sample counter
0x000a0c  ldr      r0, [r4, #0xc]       ; EXT_PORT (0x2003c050)
0x000a10  ldr      r0, [r0]
0x000a18  lsr      r0, r0, r1          ; shift down to the pin
0x000a20  and      r0, r0, #1
0x000a24  cmp      r0, r1              ; compare with the expected level (0)
0x000a28  mov      r0, #5
0x000a2c  addeq    r6, r6, #1          ; count a match (i.e. a LOW reading)
0x000a30  bl       #0xbc4              ; *** udelay(5) ***
0x000a34  add      r5, r5, #1
0x000a38  cmp      r5, #0x64           ; *** 100 samples ***
0x000a3c  blo      #0xa0c
0x000a40  cmp      r6, #0x50           ; *** 80 ***
0x000a44  movls    r0, #0              ; <= 80 -> not pressed
0x000a48  movhi    r0, #1              ; >  80 -> pressed
```

**⇒ the window is 100 samples with a `udelay(5)` between them = ≈ 500 µs**
(`VERIFIED` for the structure and the 5 µs delay; the tick = µs comes from
`0xc2c`/`0xc50` using `0x3e8` as the millisecond constant — `INFERRED`, the
absolute time base is not independently confirmed). Add the per-iteration
overhead (a register read plus a division inside `0x90c`) and the window is
**comfortably under a millisecond**.

**Can the level change during the window?** Yes in principle, but it would
have to change on a sub-millisecond timescale — an RC settle or a switching
noise edge. In practice the window is short enough that the level is
effectively frozen; the race that matters is **not** "the level flips during
the 100 samples" but **"what the level is at the one instant in the loader's
start-up when the pad is sampled"**.

Two samplings exist, and they are far apart in time: the early one at
`0x18f28` (before the parameter block is read from flash — a NAND read of
eight 0x400-byte copies, so milliseconds) and the late one at `0x19008`
(after it is parsed). **Both read the same fixed descriptor**, and the early
one is the one that sets the boot flag (`0x18f34`: `strne r5,[r4,#0x10]`), so
the early sampling is decisive and the late one is the one that prints.

### 6.3 Does the loader ever drive that pad?

**No.** The only writes the loader makes in the GPIO4 block are:

| address | written | pin | where |
|---|---|---|---|
| `0x2003c004` (DDR) | the pin's bit is **cleared** | `GPIO4_A0` | `0x9dc`–`0x9f0` — *made an input* |
| `0x2003c048` (PULL) | the pin's bit is **set** | `GPIO4_A0` | `0x9f4`–`0x9a04` — *a pull is enabled* |
| `0x2003c000` (DR) | bit 4 **cleared**, bit 4 set in DDR | `GPIO4_A4` | `0x1108` — the `PWR_HLD` line, **not** `GPIO4_A0` |

An exhaustive scan for the four GPIO4 literals in the blob gives only three
hits: `0x2003c000` in the pool at `0xb60` (the GPIO table of `0x940`) and at
`0x1140` (used by `0x10e8`/`0x1108`); `0x2003c004`, `0x2003c048` and
`0x2003c050` never appear as literals because they are computed as
`base + offset` inside `0x9a0`. **⇒ the loader configures `GPIO4_A0` as an
input with a pull, and never drives it** (`VERIFIED`).

### 6.4 The electrical situation, as far as the blob can say

* The loader **does** enable a pull on `GPIO4_A0` (`0x9f4`–`0x9a04`, the
  register at `GPIO4 + 0x48`). Whether that bit means *pull-up* or
  *pull-down* on this part is **UNKNOWN** from the blob — the loader never
  reads the register back, and the public tree's `iomux.h` pull registers are
  the **GRF** ones, not this one.
* The loader does **not** touch the GRF-level pull for GPIO4: the GRF GPIO pull
  registers are at `GRF + 0x78 … + 0x90` (`GRF = 0x20008000`, `E-223`/`E-241`),
  i.e. `0x20000078`…`0x20000090`; an exhaustive scan finds **no** occurrence of
  `0x20000088` (GPIO4's pull) or of `0x20000078`/`0x2000008c`/`0x20000090`
  anywhere in the blob (`VERIFIED`). The only GRF pull register the loader
  mentions at all is `0x20000084` (`0xc192`), which is **GPIO3**'s — i.e. the
  *alternate* recovery-key variant, not this board's.
* The loader's own iomux setup never touches `GPIO4_A0`: `GPIO4_A0` has no
  iomux field at all (`E-253`), so nothing selects it for any function.
* ⇒ the pad is a **floating input with the loader's own weak pull enabled
  during the ~0.5 ms of sampling**. The winner between that pull and the
  board's own network is decided in silicon, not by the blob (`UNKNOWN`). This
  is consistent with the measured behaviour (`E-254`): on USB power only the pad
  drifts low and the loader mistakes it for a pressed key; with the battery
  attached the board's network wins and the pad reads high.

### 6.5 The host-side lever

The check is a **one-shot** at a fixed point of the loader's start-up, and the
start-up happens at a *different wall-clock moment* depending on how the board
came up. That gives a real, code-supported lever:

* **`rkflashtool b 0` re-runs the whole start-up, and with it the key check.**
  A reset taken **long after** the board has settled (battery attached, network
  stable) samples a *different* electrical state than a reset taken 200 ms
  after power-on. `INFERRED` from the one-shot structure (`0x18f28` is executed
  exactly once per start-up; there is no polling loop around it) — the blob
  cannot prove the pad has settled by then, only that the loader samples it
  once.
* The consequence is **observable from the host**: if the reset lands in
  RockUsb the device re-enumerates as the Rockchip loader (`0x2207:0x290a`);
  if it lands on the flash-boot path the book boots the kernel instead and
  enumerates as *the book*, not as a Rockchip device. So the host can tell
  which side of the lottery it got, and can re-roll.
* The reset writes **no flash byte** (`0xd90` touches only registers), so it
  cannot damage the NAND — the same safety property that makes the authorised
  `M`/`B` RAM-boot exception acceptable (`AGENTS.md`).
* **Caveats.** `b` is on `AGENTS.md`'s forbidden list, so this is a
  recommendation, not an authorisation. And a warm reset leaves the ROM's
  boot-mode register untouched by the loader (§3.4) — whether the ROM then
  takes its own USB path is a ROM question the loader blob cannot answer.

---

## 7. Claim table

| # | claim | label | evidence |
|---|---|---|---|
| 1 | `RESETDEVICE` (`0x000006ff`) is dispatched on `cmd[15] = 0xff` and lands at file `0x2600` | **VERIFIED** | `0x2bb4` `cmp r0,#0xff`; `0x2bb8` `beq 0x2c40`; `0x2c44` `b 0x2600` |
| 2 | the command passes the loader's tag check (`"USBC"`, `cmd[13] < 4`, `cmd[14] ≤ 0x10`) | **VERIFIED** | `0x2c7c`–`0x2cac`; `cmd[13] = 0`, `cmd[14] = 0x06` |
| 3 | the handler answers the command (status 0), sleeps 10 ms, and stores the flag in `state[2]` = `0x6009a432` | **VERIFIED** | `0x2600`–`0x2638` |
| 4 | **flag `0` is normalised to `0xff`** | **VERIFIED** | `0x2628` `cmp r0,#0`; `0x2630` `moveq r0,#0xff`; `0x2634` `strbeq r0,[r1,#2]` |
| 5 | flag `0`/`0xff` → **SoC reset** (`0xd90`), no flash write | **VERIFIED** | `0x22b4` `bleq 0xd90`; `0xd90`–`0xde8`; the NAND is shut down first (`0xd78`) |
| 6 | flag `1` → parameter block parsed, the **`user`** partition looked up, then the vendor path at `0x142e0`; the USB event loop is left | **VERIFIED** | `0x22a0` → `0x2374`–`0x2380`; `0x18c30`–`0x18cb0` |
| 7 | flag `2` → **`GPIO4_A4` driven low** (the loader's power-hold line) | **VERIFIED** (register write) / **CORROBORATED** (pad identity, `E-254`) | `0x1108`–`0x1124` |
| 8 | flags `3`…`0xfe` → stay in the USB event loop | **VERIFIED** | `0x22b8` `b 0x238c`; `0x18bcc`; `0x1c80` |
| 9 | the loader **reads** the always-on word at physical `0x20038000` | **VERIFIED** | `0xc6c`–`0xc74`; literal at pool `0x1128` |
| 10 | the loader **writes** that word through `0xc78` (and clears `0x20038008` if the value changed) | **VERIFIED** | `0xc78`–`0xc90` |
| 11 | seeing `0x1888AAFF` makes the loader print *"Loader flag is ture"*, take RockUsb, **and overwrite the word with `1`** | **VERIFIED** | `0x18d1c`–`0x18d40` |
| 12 | on **every** start-up the word is rewritten to `0xC3524200 | code` | **VERIFIED** | `0x18c00`–`0x18c24` |
| 13 | ⇒ the magic `0x1888AAFF` **never survives a loader start-up**, so a warm reset cannot re-enter RockUsb through that route | **VERIFIED** (the overwrites) / **INFERRED** (the consequence) | §3.2, §3.3 |
| 14 | the loader never touches `0xFED000DC` or `0xFEF031CC` (nor their physical CRU/GRF variants `0x200000DC` / `0x200080DC`) | **VERIFIED** | exhaustive u32 scan of all 111 104 bytes; zero occurrences |
| 15 | what the **ROM** does with its own boot-mode register after a warm reset | **UNKNOWN** | the loader blob does not contain the ROM |
| 16 | on the flash-boot path the partition order is **`boot` → `recovery` → `kernel`** | **VERIFIED** | `0x188b4`/`0x188bc` (`[r5,#0x3ec]`), `0x18894`/`0x1889c` (`[r5,#0x3f0]`), `0x188ec`/`0x188f4` (`[r5,#0x3e8]`) |
| 17 | our image is in `boot`, and `boot` is tried **first** | **VERIFIED** (order) / **CORROBORATED** (the image's location, `E-…`/the live dumps) | §4.1 |
| 18 | the image is authenticated with **SHA-1 over the loaded data**, compared with the image's own `id[8]` at header+`0x240` | **VERIFIED** | `0x17c3c`–`0x17d5c`; call site `0x17ea4` |
| 19 | a digest mismatch prints **`SHA ERROR!`** on the UART and returns **−3** | **VERIFIED** | `0x17ed0` (`"SHA ERROR!\n"` at `0x18140`), `0x17ed8` `mvn r0,#3` |
| 20 | a −3 from `boot` makes the loader set the "recover" flag and fall back to **`recovery`**; if that fails too, no kernel is entered | **VERIFIED** | `0x188c8`/`0x188cc`/`0x188d0`/`0x188e8`; `0x188ac` → `0x18920` |
| 21 | the recovery key is **`GPIO4_A0`** (port 4, pin 0), **active low**, level register `0x2003C050`, 100 samples, pressed above 80 | **VERIFIED** | `0xadc`–`0xb44` (descriptor), `0x9a0`–`0x9bc` (register pointers), `0x9c4`–`0xa4c` (sampling) |
| 22 | the key check runs **after the USB controller is initialised** (`0x18ee4` → `0x12b4`) and **before the parameter block is read** (`0x18f5c` → `0x16438`) | **VERIFIED** | §6.1 |
| 23 | the sampling window is **100 × `udelay(5)` ≈ 0.5 ms** | **VERIFIED** (structure, the 5 µs delay) / **INFERRED** (tick = µs, from the `0x3e8` millisecond constant in `0xc2c`/`0xc50`) | `0xa30`–`0xa3c`; `0xbc4`; `0xc2c`; `0xc50` |
| 24 | the loader **never drives** `GPIO4_A0`: it clears its direction bit (input) and sets its pull bit | **VERIFIED** | `0x9dc`–`0x9f0`, `0x9f4`–`0x9a04`; the only other GPIO4 write (`0x1108`) touches pin 4 |
| 25 | the loader does **not** configure the GRF pull for GPIO4 (`0x20000088` is absent from the blob) | **VERIFIED** | exhaustive u32 scan |
| 26 | whether `GPIO4 + 0x48`'s set bit means pull-up or pull-down on this part | **UNKNOWN** | the loader never reads the register back |
| 27 | the "RECOVERY key is pressed" line comes from the **late** check (`0xa50`, reached from `0x19008`), while the **early** check (`0x18f28`) is silent but is the one that sets the boot flag | **VERIFIED** | `0xa78` `add r0,pc,#0xf0` → `0xb70`; `0x18f34` `strne r5,[r4,#0x10]`; `0x19008` `bl 0xa50` |
| 28 | the parameter block's combination-key list is empty on this board, so *"recovery_key=%d"* never prints | **VERIFIED** (the factory block has no `RECOVER_KEY` line) / **CORROBORATED** (`BRING-UP-RUNBOOK.md` §1) | `research/factory-firmware/extracted/parameter.txt`; `0x161b4`–`0x161c8`; `0x18f3c` clears the count |
| 29 | a warm reset re-runs the one-shot key check at a later wall-clock moment, so the sampled level can differ from a power-on sampling | **INFERRED** | the check is executed once per start-up (`0x18f28`), with no polling around it |
| 30 | `rkflashtool b` writes **no flash byte** | **VERIFIED** | the handler touches only RAM (`state[2]`) and registers (`0xd90`); a call-graph walk from the reset path reaches no flash-write routine (§2.1) |

---

## 8. Two corrections to existing notes (recorded here, not applied there)

Both fall out of the same disassembly and are **not** edited into their own
files, which belong to other work.

1. `research/boot/flash-path/KERNEL-LOAD-FROM-NAND.md` row 11 reads:
   *"`0x187f4 add r1,pc,#0x150` → pool `0x18954` = `0x6009a814`; `0x187fc blx
   0x195b8` (strstr) on `param+0x30`"*. Resolved mechanically, the literal slot
   for that instruction is **`0x1894c`**, and the word there is the **string
   `"root=/dev/nfs"`**, not a pointer. The pointer `0x6009a814` lives at pool
   slot **`0x1895c`** and is read at `0x18810` as a **global flag** (the
   "recover" flag), not as a `CMDLINE` substring. The searched buffer at
   `0x187f8` is `param+8`, not `param+0x30` (`param+0x30` is the `CMDLINE`,
   and it is searched at `0x1883c` for `"root="`). The *effect* the note
   describes — a match skips `boot`/`recovery` and loads `kernel` only — is
   confirmed (`0x18808 bne 0x188ec`); only the identification of the string and
   of the buffer was wrong.
2. `E-254` places the boot-mode-code → RockUsb mapping at **code 2**. Re-resolved
   mechanically, the jump table at `0x18d68` has its slots at
   `0x18d6c + 4·code` (ARM's `ADD PC, PC, Rm, LSL #2` uses PC+8), so **code 1**
   reaches `0x18d8c` — *"Set g_BootRockusb=TRUE"*, boot flag `2` → RockUsb —
   while **code 2** falls into the default arm at `0x18ee4` (the normal boot).
   Codes 0, 2, 5 and ≥8 share that default arm.

---

## 9. Reproduction

All of it is offline; nothing below touches the device.

```bash
mkdir -p /tmp/reset-verb && cd /tmp/reset-verb
cp ~/backups/2026-11-09-images-and-captures/loader-out/FlashBoot.dec.bin .
sha256sum FlashBoot.dec.bin     # 02efef9d…64c1

python3 armdis.py 0x2b60 0x2bd0   # the dispatcher tail: cmp r0,#0xff / beq 0x2c40
python3 armdis.py 0x2c40 0x2c80   # the 0xff trampoline -> b 0x2600
python3 armdis.py 0x2600 0x2640   # the RESETDEVICE handler
python3 armdis.py 0x2294 0x22c0   # the flag dispatcher (state[2])
python3 armdis.py 0xd90 0xdf0     # the SoC reset
python3 armdis.py 0x18d1c 0x18d48 # the loader-flag path (and the write of 1)
python3 armdis.py 0x18c00 0x18c30 # the boot-mode code path (and the write of 0xC3524200|code)
python3 armdis.py 0xc6c 0xc94     # the read and the write of 0x20038000
python3 armdis.py 0x187e0 0x188b4 # flash_boot: boot -> recovery -> kernel
python3 armdis.py 0x17ea0 0x17ee0 # the SHA-1 check and the "SHA ERROR!" branch
python3 armdis.py 0x9c4 0xa50     # the key sampler
python3 armdis.py 0xadc 0xb60     # the key descriptor (port 4, pin 0, active low)
python3 armdis.py 0x18ee0 0x19010 # the start-up order around the key check
```

Helpers used (`/tmp/reset-verb/`): `armdis.py` (capstone wrapper),
`pool.py` (literal-pool words), `refs.py` (every literal occurrence + every
`ldr rX,[pc,#imm]` that reaches it), `xref.py` (PC-relative string references).

**Companion documents.** `research/boot/EXEC-SDRAM-HANDOVER.md` (the
dispatcher and the USB command frame), `research/boot/tools/RKFLASHTOOL-VERBS.md`
§2.1 (the host side of `b`), `research/boot/flash-path/KERNEL-LOAD-FROM-NAND.md`
(what is read from NAND and how it is validated),
`research/device/LOADER-ENTRY.md` + `E-254` (the always-on word and the
recovery key), `research/device/BRING-UP-RUNBOOK.md` §1 (the live
`RECOVERY key is pressed` capture).
