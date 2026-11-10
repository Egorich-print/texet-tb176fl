# The loader hand-over failed on the board — why, and what the factory does differently

**Date:** 2026-11-10 · **Board:** teXet TB-176FL (Rockchip RK2906/RK2918-class, Cortex-A8) ·
**Subject:** our kernel's `reboot loader` hand-over (`firmware/kernel/src/loader_reboot.rs`)
vs. the factory kernel's own hand-over.

**Objects (static reads only — no hardware was touched):**

| blob | identity |
|---|---|
| factory kernel | `research/device/rkflashtool/kernel-from-device.bin` = `/tmp/texet-work/kernel_0.Image`, sha256 `8d4c01a8…74b5c`, 5 339 176 bytes, **load base `0xC0408000`** — *every* "factory file" offset below is `vaddr − 0xC0408000` |
| factory loader | `~/backups/2026-11-09-images-and-captures/loader-out/FlashBoot.dec.bin`, sha256 `02efef9d…64c1`, 111 104 bytes — flat, so **every address in it is a file offset** |
| mask-ROM DDR blob | `~/backups/2026-11-09-images-and-captures/loader-out/RK29XX_DDR_USB_V2.0.dec.bin`, 3 840 bytes — the code that prints *"Loader DDR Init Version 2.06"* |

**Method.** `tools/kernel-recover/disasm.py` (capstone 5.0.7, ARM) for the factory
kernel; capstone directly for the two loader blobs. Reused the conventions of
`research/boot/EXEC-SDRAM-HANDOVER.md` §1 and `research/boot/RESET-VERB-SEMANTICS.md`
("Method"). **No `rkflashtool`, no USB, no UART** — the board was in the owner's hands.

**Labels.** `VERIFIED` = read out of the instruction bytes (or computed over them) ·
`INFERRED` = follows from the bytes plus one premise that is not itself verified here ·
`HYPOTHESIS` = plausible, not proven · `UNKNOWN` = the bytes do not decide it.

---

## 0. The short answer

**The single most likely cause of the failure:**

> Our kernel executed `mov pc, #0` into **physical `0x00000000`** — the always-on
> CPU SRAM — which the factory kernel **fills with a 0x2600-byte reset stub at
> every boot** (`rk29_sram_init`, factory file `0x005950`, copying the factory's
> code block from factory file `0x515000` to the SRAM base and its data block from
> `0x517600`), and which **our kernel never wrote**. The CPU therefore fetched
> whatever was there; if it was zeros the first instruction is `udf #0`, and with
> the MMU off the exception vector base is *also* `0x00000000` — so the undefined
> instruction re-entered itself, forever, with no output of any kind: exactly the
> observed "no loader banner, no USB, no exception message, 40 s of silence".

Three further differences from the factory are documented below and must be fixed
too, but **none of them explains a total silence on its own**:

1. our kernel performs **none** of the factory's clock gating (25 register writes,
   §Q3);
2. our kernel performs **none** of the factory's cache maintenance (the factory
   calls a hook table at `0xC0920328` *before* the copy, factory file
   `0x005980`) — **corrected 2026-11-10 (`E-267`)**: that call is the factory's
   `flush_cache_all()`, **not** an "enable the CPU-SRAM clock" step, and there is
   **no** CPU-SRAM clock gate at all, so nothing had to be enabled;
3. our kernel jumps to `0` **from the kernel in DRAM**, whereas the factory jumps to
   `0` **from inside the CPU SRAM**, with the MMU already off and the caches
   already invalidated — the factory's cleanup block runs *in the SRAM* (§Q4).

And one **refutation** that matters for the fix: `E-254`'s "the factory's own data
table lists `0xFEF031CC` and `0x20038000` side by side ⇒ two windows onto the same
word" is **wrong**. They are two different words in two different blocks; the
bridge between them is the **timer-0 handoff**, which the factory's SRAM-resident
routine performs and which our kernel already performs itself.

---

## 1. The factory's own address map, read out of its iomap tables

The factory kernel registers two iomap tables. Both were recovered from the image;
the row layout is `{vaddr, phys_pfn, size, section_index}` and `create_mapping`
computes the physical base as **`entry[1] << 12`** (`lsl r6, r6, #0xc` at factory
file `0x0040F4`; the base is then written into the PTE at `0x00419C` and advanced by
1 MiB per section at `0x0041A0`). `VERIFIED`.

### 1.1 The device table — 24 rows, factory file `0x01E908`

| virtual | physical | what it is |
|---|---|---|
| `0xFED00000` | `0x20000000` | **CRU** |
| `0xFED04000` | `0x20004000` | CRU clock-gate block |
| `0xFED08000` | `0x20008000` | **GRF** |
| `0xFED38000` | `0x20038000` | **timer 0** |
| `0xFED3A000` | `0x2003A000` | the loader's tick timer |
| `0xFED3C000` | `0x2003C000` | GPIO4 |
| `0xFED3E000` | `0x2003E000` | GPIO6 |
| `0xFED60000` | `0x20060000` | **UART console** |
| `0xFEB0C000` | `0x1010C000` | always-on |
| `0xFEB24000` | `0x10124000` | always-on (the mask-ROM DDR blob writes this one) |
| `0xFEB2C000` | `0x1012C000` | always-on |
| `0xFEB2E000` | `0x1012E000` | always-on (16 KiB; **ends at `0x1012FFFF`** — the CPU SRAM starts at `0x10130000` right behind it) |

`VERIFIED` (every row read out of the image; the CRU/GRF/UART/GPIO rows agree with
the loader's own literals `0x20008000`, `0x20060000`, `0x2003C000`, `0x2003E000`).

### 1.2 The CPU-SRAM table — one row, factory file `0x01EA94`

```
file 0x01EA94:  vaddr = 0xFEF00000   phys_pfn = 0x00000000   size = 0x00100000   index = 0x00000009
```

⇒ **virtual `0xFEF00000` → physical `0x00000000`**, one 1 MiB window. `VERIFIED`
(`phys_pfn = 0` and `phys_base = phys_pfn << 12 = 0`).

⇒ **virtual `0xFEF031CC` → physical `0x000031CC`.** `VERIFIED`.

---

## Q1 — The boot-reason address: which physical word does the factory's write land on?

**Answer: physical `0x000031CC` — the CPU-SRAM word — and *not* the word the loader
reads (`0x20038000`, timer 0). Our kernel's write address is therefore right, but
our kernel's *reason* for writing it ("the loader reads that word") is wrong; the
loader reads timer 0, and the reason is carried there across the reset.**

The chain, with every link read out of the bytes:

```
   factory kernel (MMU on)                          loader (MMU off, in DRAM)
   ─────────────────────────                        ────────────────────────
   write  0xFEF031CC ← 0x1888AAFF                   read   0x20038000
          (factory file 0x039FE0,                        (loader file 0x00C6C,
           r2 = 0xFEF031CC from pool                        literal in pool 0x1128)
           0x03A2BC)
          │ virtual 0xFEF00000 → physical 0
          ▼
   physical 0x000031CC  =  the CPU-SRAM word
          │
          │ the factory's SRAM-resident routine reads it back through the
          │ always-on high alias: ldr r1,[r2,r3] with r2 = 0xFEF031CC,
          │ r3 = 0x11230000  ⇒  0x101331CC   (factory file 0x516768)
          ▼
   physical 0x101331CC  =  the same word, second alias
          │
          │ the factory's SRAM-resident routine parks it in timer 0:
          │ strne r3,[r2,#8]  → 0x20038008 ← 0
          │ strne r1,[r2]     → 0x20038000 ← reason
          │ (factory file 0x516858 / 0x51685C, r2 = 0x20038000 from pool 0x5168A0)
          ▼
   physical 0x20038000  =  timer 0's counter  →  the loader reads it here
```

**The alias `0x000031CC ≡ 0x101331CC` is `INFERRED` from one premise: the factory's
own live success.** On 2026-11-08 the factory kernel's `reboot bootloader` produced
`Loader flag is ture` on the console (`research/device/LOADER-ENTRY.md` §2). That
line is printed **only** when the loader reads `0x1888AAFF` at `0x20038000`
(loader file `0x18D1C`–`0x18D40`, re-verified below), and timer 0 can only have
been filled by the SRAM-resident routine reading a **non-zero** reason at
`0x101331CC`. The factory wrote that reason through virtual `0xFEF031CC`, i.e.
physical `0x000031CC`. ⇒ the two addresses are the same word. The constant
`0x11230000` is exactly `0x10130000 − 0xFEF00000` (mod 2³²), i.e. the tree's
`&reboot_reason − SRAM_CODE_OFFSET + 0x10130000` folded by the compiler — which
independently names the CPU SRAM's physical base `0x10130000`. `CORROBORATED`.

**⇒ Our kernel's address handling is correct.** It writes `0x000031CC` (the CPU-SRAM
word) and reads `0x101331CC` (the same word through the high alias) — exactly what
the factory does. `E-248` was right about this.

**⇒ `E-254`'s inference is refuted.** "The factory's own data table (file `0x516890`)
lists `0xFEF031CC` and `0x20038000` side by side" is a statement about the **literal
pool of the SRAM-resident reset routine** (factory file `0x516890`–`0x5168A0`:
`0x11230000`, `0xFEF031CC`, `0x19A00`, `0xD9FDFDC0`, `0x20038000`) — an adjacency of
constants, **not** a mapping table. `0x20038000` is **timer 0's counter** (iomap row
`0xFED38000 → 0x20038000`, factory file `0x01E908`), a different block from the CPU
SRAM. The two are connected by the timer-0 handoff, not by an alias. `VERIFIED`
(refutation), `INFERRED` (the alias claim above).

---

## Q2 — The reset's assert/release: does the factory leave the reset asserted?

**Answer: the factory *releases* it, exactly as our code does. The reset is a
*pulse*, not a latched reset — and the factory's final act is `mov pc, #0`, the
same instruction ours executes.**

The factory's SRAM-resident reset routine, quoted from factory file
`0x516760`–`0x51688C` (`VERIFIED`, every instruction re-read):

```
0xC091E760  ldr   r3, [pc, #0x128]   ; pool 0xC091E890 = 0x11230000
0xC091E764  ldr   r2, [pc, #0x128]   ; pool 0xC091E894 = 0xFEF031CC
0xC091E768  ldr   r1, [r2, r3]       ; reason = [0x101331CC]
0xC091E76C  mrc   p15, #0, r3, c1, c0, #0
0xC091E770  bic   r3, r3, #1         ; MMU off
0xC091E774  bic   r3, r3, #0x2000    ; vector bit
0xC091E778  bic   r3, r3, #0x1000    ; I-cache off
0xC091E77C  bic   r3, r3, #4         ; D-cache off
0xC091E780  bic   r3, r3, #0x800     ; branch prediction off
0xC091E784  bic   r3, r3, #0x10000000 ; TEX remap off
0xC091E788  mcr   p15, #0, r3, c1, c0, #0
0xC091E78C  mov   r3, #0
0xC091E790  mcr   p15, #0, r3, c8, c7, #0   ; TLB invalidate
0xC091E794  mcr   p15, #0, r3, c7, c5, #6   ; BTC invalidate
0xC091E798  dsb   sy
0xC091E79C  isb   sy
0xC091E7A0  b     #0xC091E7C0

0xC091E7C0  ldr   r2, [pc, #0xd0]    ; pool 0xC091E898 = 0x19A00
0xC091E7C4  mov   r3, #0x20000000    ; CRU
0xC091E7C8  str   r2, [r3, #0x74]    ; SOFTRST2_CON ← 0x00019A00
0xC091E7CC  dsb   sy
0xC091E7D0  mov   r3, #0x82         ; 130 spins
...
0xC091E7E0  mov   r3, #0x20000000
0xC091E7E4  mvn   r2, #0
0xC091E7E8  str   r2, [r3, #0x74]    ; SOFTRST2_CON ← 0xFFFFFFFF
0xC091E7EC  str   r2, [r3, #0x70]    ; SOFTRST1_CON ← 0xFFFFFFFF
0xC091E7F0  ldr   r2, [pc, #0xa4]    ; pool 0xC091E89C = 0xD9FDFDC0
0xC091E7F4  str   r2, [r3, #0x6c]    ; SOFTRST0_CON ← 0xD9FDFDC0
0xC091E7F8  dsb   sy
0xC091E7FC  movw  r3, #0x514        ; 1300 spins
...
0xC091E80C  mov   r2, #0x20000000
0xC091E810  str   r3, [r2, #0x6c]    ; SOFTRST0_CON ← 0      (r3 == 0 after the countdown)
0xC091E814  str   r3, [r2, #0x70]    ; SOFTRST1_CON ← 0
0xC091E818  ldr   r3, [pc, #0x78]    ; 0x19A00
0xC091E81C  str   r3, [r2, #0x74]    ; SOFTRST2_CON ← 0x00019A00
0xC091E820  dsb   sy
0xC091E824  mov   r3, #0x82         ; 130 spins
...
0xC091E834  mov   r2, #0x20000000
0xC091E838  str   r3, [r2, #0x74]    ; SOFTRST2_CON ← 0      (RELEASED)
0xC091E83C  dsb   sy
0xC091E840  mov   r3, #0x82         ; 130 spins
...
0xC091E850  cmp   r1, #0
0xC091E854  ldrne r2, [pc, #0x44]    ; pool 0xC091E8A0 = 0x20038000
0xC091E858  strne r3, [r2, #8]      ; timer0 +8  ← 0
0xC091E85C  strne r1, [r2]          ; timer0 +0  ← reason
0xC091E860  b     #0xC091E880
0xC091E880  dsb   sy
0xC091E884  isb   sy
0xC091E888  mov   pc, #0             ; ← the final act
```

**⇒ Our module reproduces this sequence instruction for instruction** — the assert
values (`0x00019A00`, `0xFFFFFFFF`, `0xD9FDFDC0`), the release order, the delays
(130 / 1300 / 130 / 130 spins), the timer-0 pair and the final `mov pc,#0`.
`VERIFIED` (factory) / `VERIFIED` (our module matches). So the *reset* is **not**
the difference, and our jump is **not** an invented mechanism.

**What is different is where the jump starts from.** The factory's `mov pc,#0` is
reached **inside the CPU SRAM**, with the MMU already off, the caches already
disabled and the TLB already invalidated — because the factory *runs* its reset
routine out of the always-on SRAM, so that it still works after the SoC's internal
resets pull the DRAM and the caches out from under it. Our kernel runs the same
code **from DRAM at `0x60408000`**, and jumps to `0` from there. See §FQ2 and §Q4.

---

## Q3 — The clock gating: which registers, which values?

**The factory gates the clocks before the reset. Our kernel does none of it.**
All rows `VERIFIED` (factory file `0x03A02C`–`0x03A284`; virtual addresses in the
factory, physical in the table below).

| # | physical | value | factory file |
|---|---|---|---|
| 1 | `0x20008058` (GRF+0x58) | `&= ~0xC0` (pin mux) | `0x03A060`–`0x03A068` |
| 2 | `0x20083004` | `&= ~0x8` | `0x03A06C`–`0x03A074` |
| 3 | `0x20050000` | 0x40 bytes ← 0 (`__memzero`) | `0x03A078` |
| 4 | `0x20000010` (CRU+0x10) | `&= ~0x3` | `0x03A030`–`0x03A038` |
| 5 | `0x20000010` | `&= ~0xC` | `0x03A080`–`0x03A088` |
| 6 | `0x20000010` | `&= ~0x30` | `0x03A0A4`–`0x03A0AC` |
| 7 | `0x2000005C` (CRU+0x5C) | `← 0` | `0x03A0C8` |
| 8 | `0x20000060` | `← 0` | `0x03A0D0` |
| 9 | `0x20000064` | `← 0` | `0x03A0D8` |
| 10 | `0x20000068` | `← 0` | `0x03A0E0` |
| 11 | `0x20000068` | `← 0x00012802` | `0x03A12C` |
| 12 | `0x20004010` (CRU+0x4010) | `&= ~0x10`, then poll `0x2000401C` until bit 4 reads 0 | `0x03A14C`–`0x03A160` |
| 13 | `0x20004010` | `&= ~0x20`, poll until bit 5 reads 0 | `0x03A17C`–`0x03A190` |
| 14 | `0x20004010` | `&= ~0x40`, poll until bit 6 reads 0 | `0x03A1AC`–`0x03A1C0` |
| 15 | `0x20000068` | `← 0` | `0x03A1D8` |
| 16 | `0x2000002C` (CRU+0x2C) | `(old & ~0x1FF) \| 0x1C` | `0x03A204` |
| 17 | `0x20000030` (CRU+0x30) | `(old & ~0xFC0003) \| 0x5C0000` | `0x03A21C` |
| 18 | `0x20000034` (CRU+0x34) | `(old & ~0x3FC007) \| 0x200000` | `0x03A234` |
| 19 | `0x200080C0` (GRF+0xC0) | `&= ~0x200000` | `0x03A244` |
| 20 | `0x200080BC` (GRF+0xBC) | `&= ~0x200` | `0x03A250` |
| 21 | `0x15000000` | `← 0` | `0x03A260` |
| 22 | `0x10100000` | `← 0` | `0x03A268` |
| 23 | `0x10121C0C` | `← 0` | `0x03A274` |
| 24 | `0x10121C18` | `← 0` | `0x03A278` |
| 25 | `0x10121C1C` | `← 0x200` | `0x03A280` |

Between every step the factory executes `dsb sy` and a spin delay (13 or 130 spins
or the longer `0x1D4C0` loop at `0x03A164`/`0x03A194`/`0x03A1C4`).

**Could the missing clock gating explain a silent hang?** `HYPOTHESIS`, and the
honest answer is **no, not by itself**: if the soft reset had completed, the mask
ROM's DDR blob would have run and printed *"Loader DDR Init Version 2.06"* within
half a second (it is the blob's own string at offset `0x0B30`), because that blob
initialises the UART itself (`0x20060000`, blob offset `0x0CC8`; the port is set up
at `0x0BC8`–`0x0C00`). We saw **no banner at all**, so the ROM's DDR initialiser
never got to speak. Leaving the clocks *on* (which is what our kernel did) is the
normal state and would not make the DDR initialiser hang. The gating is a real
difference to fix, but it is not the primary cause. `INFERRED`.

Note also that the factory's reset path is entered through a
**function-pointer table at `0xC0920328`** (BSS — not in the image file):
`rk29_sram_init` calls entry `[0]` *before* the copy (factory file `0x005980`, with
`r0 == 0`) and entry `[3]` after it (cache flush, `0x0059CC`); `rk29_arch_reset`
calls entries `[0]` and `[1]` right before the SRAM reset (`0x03A290`, `0x03A298`).
**Corrected 2026-11-10 (`E-267`):** entry `[0]` is **not** the "enable the
CPU-SRAM clock" step — that hypothesis is **refuted**. There is **no** CPU-SRAM
clock gate in the CRU at all, and the factory copies into the SRAM *before* it
configures a single clock (`rk29_sram_init` at factory file `0x6410`, before
`rk29_clock_init2` at `0x6420`), so a gated SRAM could not have survived that
order. The table is the factory's **cache/MMU-maintenance hook table** — its 34
call sites are `paging_init`, `early_trap_init`, `arm_syscall`,
`__flush_dcache_page`, `__flush_anon_page`, `dma_cache_maint`, … — and entry `[0]`
sits exactly where the public `arch/arm/mach-rk29/sram.c` has
**`flush_cache_all()`**. `VERIFIED`. The block's *first* function is a clock-gate
helper that writes `0x20004010` and polls `0x2000401C` — that helper is the
factory's own clock code, **not** what entry `[0]` points at.

---

## Q4 — The jump target: verify the factory's cleanup block, and where it jumps

**The cleanup block matches our module instruction for instruction.** `VERIFIED`
against factory file `0x51676C`–`0x51679C` (quoted in Q2 above). One correction to
the module's *doc comment* (not its code): the branch-prediction bit is **bit 11
(`0x800`)** and the TEX-remap bit is **bit 28 (`0x10000000`)** — the module's prose
lists "branch prediction" and "TEX remap" in the same order as the factory, and its
code clears exactly `(1<<0)|(1<<13)|(1<<12)|(1<<2)|(1<<11)|(1<<28)`, which is right.

**Caches: the factory does not flush them — it *disables* them** (bits 12, 2 and 11
of SCTLR cleared) and then invalidates the TLB (`mcr p15,0,r3,c8,c7,0`) and the
branch-target cache (`mcr p15,0,r3,c7,c5,6`), followed by `dsb sy; isb sy`
(factory file `0x516798`/`0x51679C`). Our module does the same (`dsb`, `isb` inside
the same asm block). `VERIFIED`.

**The factory's final act is `mov pc, #0`** — factory file `0x516888`, i.e.
**physical `0x00000000`** (the MMU is off, the vector bit is cleared). It does
**not** jump to any other ROM address, and it does not latch the reset.

**⇒ The factory jumps to address zero, and so do we. The difference is what lives
at address zero.** The factory kernel *puts something there at every boot* — see
§FQ2. We put nothing.

**Is physical `0x00000000` the mask ROM?** `UNKNOWN` from the artefacts in hand —
but it is certainly **writable RAM in the factory's own address map**: the factory
memset 12 KiB there and copied 0x2600 bytes of code there through the iomap window
(`rk29_sram_init`, §FQ2). A mask ROM cannot be written, so whatever the SoC's
*reset vector* is, it is **not** simply "the ROM at 0" from the factory's point of
view. The mask ROM's own code we *do* have (the DDR blob) works entirely in the
always-on domain `0x1012xxxx` and the APB `0x2000xxxx`; it contains **no** reference
to `0x00000000`, `0x10130000`, `0x101331CC` or `0x000031CC` (exhaustive u32 scan of
all 3 840 bytes). `VERIFIED`.

---

## Q5 — The timer-0 hand-over: is our write right, and does the loader read it back?

**Yes to both.**

*Factory side* (factory file `0x516850`–`0x51685C`): `if (reason) { [0x20038008] = 0;
[0x20038000] = reason; }` — where `0x20038000` comes from the literal pool at
factory file `0x5168A0`. `VERIFIED`.

*Our side* (`firmware/kernel/src/loader_reboot.rs`, `reset_soc`): `timer0 +0x08 ← 0`
then `timer0 +0x00 ← reason`. Same two writes, same order, same addresses. `VERIFIED`.

*Loader side* (re-verified here, `FlashBoot.dec.bin`):

```
0x00C6C  ldr  r0, [pc, #0x4B4]   ; pool 0x1128 = 0x20038000
0x00C70  ldr  r0, [r0]           ; read the word
0x00C74  bx   lr

0x00C78  ldr  r1, [pc, #0x4A8]   ; pool 0x1128 = 0x20038000
0x00C7C  ldr  r2, [r1]
0x00C80  cmp  r2, r0
0x00C84  movne r2, #0
0x00C88  strne r2, [r1, #8]      ; if it changed, clear 0x20038008
0x00C8C  strne r0, [r1]          ; and write the new value

0x18D1C  bl   #0xC6C              ; read 0x20038000
0x18D20  ldr  r1, [pc, #0x12C]    ; pool 0x18E54 = 0x1888AAFF
0x18D24  mov  sb, #2
0x18D28  cmp  r0, r1
0x18D2C  bne  #0x18D44
0x18D30  add  r0, pc, #0x120      ; pool 0x18E58 = "Loader flag is ture\n"
0x18D34  blx  #0x19254            ; printf
0x18D38  str  sb, [r4, #0x10]     ; boot flag = 2  -> RockUsb
0x18D3C  mov  r0, #1
0x18D40  bl   #0xC78              ; and the word is overwritten with 1
```

`VERIFIED`. **So `0x20038000` is timer 0's counter register and it is where the
loader looks.** The word is **consumed**: after the magic is seen the loader writes
`1` over it, and independently `0x18C00`–`0x18C24` rewrites it as `0xC3524200|code`
on every start-up (see `research/boot/RESET-VERB-SEMANTICS.md` §3.3) — the magic
survives exactly one warm reset. `VERIFIED`.

**One live risk in our code (not a cause of this failure, but a real one):** our
`reset_soc` performs the timer-0 write **only `if reason != 0`**, and `reason` is
read from `0x101331CC`. If that read ever returns 0 (because the write to
`0x000031CC` did not land — **not** because the CPU-SRAM clock is off: there is no
such gate, `E-267`), the timer-0 handoff is silently
skipped and the loader would come up in its normal flash-boot path with no
explanation. Our module never verifies that the write landed. `VERIFIED` (the
conditional exists) / `INFERRED` (the risk).

---

## Q6 — The decisive question: what does the ROM do with the boot-mode register?

### 6.1 The address: `GRF + 0xDC` is right; `CRU + 0xDC` was wrong

The factory's store, re-read (factory file `0x03A020`):

```
0xC044201C  ldr  r2, [pc, #0x2A4]   ; pool 0xC04422C8 = 0xFED08FFF
0xC0442020  str  r3, [r2, #-0xF23]  ; ⇒ 0xFED08FFF - 0xF23 = 0xFED080DC
```

`0xFED080DC` = **GRF + 0xDC** (iomap row: virtual `0xFED08000` → physical
`0x20008000`), so the physical address is **`0x2000_80DC`**. `VERIFIED`.

⇒ **`E-248`'s wording ("GRF+0xDC, not CRU") is CONFIRMED**, and the earlier
`E-205` / `research/device/LOADER-ENTRY.md` §1.3 wording ("`0xFED000DC ← 6`, the
**CRU** boot-mode register, `CRU_BASE = 0xFED00000`") is **REFUTED** — the store is
to `0xFED080DC`, not `0xFED000DC`. Our module's address is right.

The value is **6**, loaded by `mov r3, #6` at factory file `0x039FB4`. `VERIFIED`.

### 6.2 The loader never touches it

An exhaustive u32 scan of all 111 104 bytes of `FlashBoot.dec.bin` finds
**zero** occurrences of `0x200080DC`, `0x200000DC`, `0xFED080DC` or `0xFED000DC`.
`VERIFIED` (re-run for this note). ⇒ the loader neither reads nor writes the
boot-mode register; **the ROM** is the only thing that can read it.

### 6.3 What mode 6 means — and what actually put the board into RockUsb

**`UNKNOWN`, and here is why it does not matter as much as the notes assume.**

The mask ROM is not in our hands: the only ROM code we have is the DDR-init blob
inside the RKFW container (3 840 bytes), and it does **not** read `GRF+0xDC` — it
touches the GRF only at `+0xB8` (a status bit it polls) and `+0x58` (pin mux),
blob offsets `0x03A8`, `0x0B24`. `VERIFIED`.

But the decisive observation is the factory's own live session
(`research/device/LOADER-ENTRY.md` §2, 2026-11-08): the factory wrote
`GRF+0xDC ← 6`, the SoC restarted, and what came up was **`FlashBoot`** — the
*flash* loader — which then printed **`Loader flag is ture`** and took RockUsb.

⇒ **The RockUsb decision was taken by the loader from the timer-0 magic, not by the
ROM from the boot-mode register.** The `6` in `GRF+0xDC` selects the ROM's own
boot *source* (USB loader vs. flash loader) — a question that only the ROM can
answer — but **it is not what puts the board into RockUsb**. `VERIFIED` (the live
log) / `INFERRED` (the conclusion).

That is good news for the fix: **the two things our kernel must get right are (a)
the SoC must actually restart, and (b) timer 0 must carry `0x1888AAFF`.** The
boot-mode register is a third, independent thing — worth setting (it costs one
write, and the factory sets it), but **not** the thing that failed.

---

## FQ1 — Is physical `0x00000000` RAM or the mask ROM?

**RAM.** `VERIFIED` that the factory *writes* there: `rk29_sram_init` memsets
`0x3000` bytes at the SRAM base and copies `0x2600` bytes of code into it
(§FQ2), through the iomap window whose row is `phys_pfn = 0` ⇒ physical
`0x00000000`. A mask ROM cannot be written. `INFERRED` that this is the always-on
**CPU SRAM**'s low alias (the always-on domain the ROM's own DDR blob uses is
`0x1012xxxx`, and the CPU SRAM sits at `0x10130000`, immediately behind the last
iomap row `0x1012E000`+0x2000) and that the mask ROM is **not** at address zero.

**The loader's literals show the same picture:** the loader's whole physical
vocabulary is `0x2000xxxx` (APB), `0x1018xxxx`/`0x1010xxxx`/`0x15000000`
(always-on) and `0x6000xxxx` (DRAM) — never `0x0000xxxx`. `VERIFIED`.

---

## FQ2 — The factory's SRAM-resident reset stub: what it copies, where, and what it is

`rk29_sram_init` — factory file `0x005950`–`0x005A14` (`VERIFIED`):

```
0xC040D954  ldr  r0, [pc, #0xB8]    ; pool 0xC040DA14 = 0xC0426A94 (sram_code_iomap)
0xC040D958  mov  r1, #1
0xC040D95C  bl   #0xC040C9E8       ; iotable_init(): map virtual 0xFEF00000 -> physical 0
0xC040D960  dsb  sy
0xC040D964  mov  r5, #0
0xC040D968  mcr  p15, #0, r5, c8, c7, #0
0xC040D96C  mcr  p15, #0, r5, c7, c5, #6
0xC040D974  ldr  r8, [pc, #0x98]    ; pool 0xC040DA18 = 0xC0920328  (cache/MMU hook table)
0xC040D97C  mov  lr, pc
0xC040D980  ldr  pc, [r8]           ; >>> table[0]  (called BEFORE the copy, r0 == 0)
0xC040D984  ldr  r4, [pc, #0x90]    ; pool 0xC040DA1C = 0xFEF00000
0xC040D988  ldr  sl, [pc, #0x90]    ; pool 0xC040DA20 = 0xFEF02600
0xC040D990  ldr  r7, [pc, #0x8C]    ; pool 0xC040DA24 = 0xC091D000  (code source)
0xC040D998  bl   #__memzero         ; memset(0xFEF00000, 0, 0x3000)
0xC040D9A8  bl   #__memzero         ; memset(0xFEF03000, 0, 0x1000)
0xC040D9B4  mov  r0, r4             ; dst = 0xFEF00000
0xC040D9B8  bl   #memcpy            ; memcpy(0xFEF00000, 0xC091D000, 0x2600)
0xC040D9CC  ldr  pc, [r8, #0xC]     ; >>> table[3]  (cache flush over [0xFEF00000,0xFEF02600))
0xC040D9E4  bl   #printk            ; "CPU SRAM: copied sram code from %p to %p - %p\n"
0xC040D9F4  bl   #memcpy            ; memcpy(0xFEF03000, 0xC091F600, 0x228)
0xC040DA08  bl   #printk            ; "CPU SRAM: copied sram data from %p to %p - %p\n"
```

**So the factory installs, at every boot, in the always-on CPU SRAM:**

| what | source | length | destination (virtual) | destination (physical) |
|---|---|---|---|---|
| **code block** | factory file `0x515000` (`0xC091D000`) | **0x2600** | `0xFEF00000` | `0x00000000` |
| **data block** | factory file `0x517600` (`0xC091F600`) | **0x228** | `0xFEF03000` | `0x00003000` |

`VERIFIED`. The two `printk` format strings (factory file `0x459B88`/`0x459BB7`:
`"CPU SRAM: copied sram code from %p to %p - %p\n"`) name the region **"CPU SRAM"**
— the factory calls it that.

**And it runs at every boot.** `rk29_sram_init` (`0xC040D950`, `T` in `System.map`)
has exactly **one** caller in the image: `machine_rk29_mapio` at `0xC040E410`
(factory file `0x06410`) — the board's early machine init, the same place that
brings up the iomap. `VERIFIED` (exhaustive `bl`/`b` scan of the image).

**Inside the code block:**

* the **reset routine** at block offset **0x1760** (factory file `0x516760`,
  vaddr `0xC091E760`) — the routine quoted in Q2;
* the **clock-gate helper** at block offset **0** (factory file `0x515000`) — it
  writes `CRU+0x4010` (`0xFED04010`) and polls `CRU+0x401C` (`0xFED0401C`); it is
  the first thing in the block, `VERIFIED`;
* a small literal pool at block offset `0x1710` (factory file `0x516710`) holding
  `0xFE0D0000`, `0x0007A010`, `0x000F4240`, `0xFEF03000` and the hook-table
  pointer `0xC0920328` — `VERIFIED`.

**Inside the data block:** the **boot-reason word** at data offset **0x1CC**
(virtual `0xFEF031CC` = physical `0x000031CC`) — the factory kernel overwrites it
at reset time; its initial value comes from the image at factory file
`0x517600 + 0x1CC = 0x5177CC`. `VERIFIED`.

**And the factory calls the reset routine by its physical address:**

```
0xC044229C  ldr  r3, [pc, #0x44]    ; pool 0xC04422E8 = 0x10131760
0xC04422A0  blx r3                  ; >>> the SRAM-resident reset routine
```

`0x10131760` = `0x10130000 + 0x1760` — i.e. **the reset routine's physical address
through the CPU SRAM's high alias**, the same offset at which it sits in the block.
`VERIFIED`. **This is the single most important number in this note**: it pins the
CPU SRAM's physical base at `0x10130000` and proves that the block really is
executed *from the SRAM*.

**⇒ Our kernel has no equivalent of §FQ2.** It never writes to the CPU SRAM except
the single word at `0x000031CC`, so the code the factory would have executed at
address zero is not there.

---

## FQ3 — What should our kernel do? Four options, judged

### (a) Install our own reset stub at physical 0 — **recommended**

*What it requires.* Write a small code block into the CPU SRAM before the reset,
and enter it with the MMU off. The *simplest and highest-fidelity* version is not
to write new code at all: **copy the factory's own two blocks** — factory file
`0x515000` (0x2600 bytes) and `0x517600` (0x228 bytes) — into physical
`0x00000000` and `0x00003000`, then call the factory's reset routine at physical
`0x10131760` (or `0x00001760`) and let *it* do the cleanup, the soft reset, the
timer-0 handoff and the final `mov pc,#0`. That is the factory's sequence, byte
for byte, and the bytes are already in this repository's `kernel-from-device.bin`.

*What it risks.* The blocks are 32-bit ARM code that runs with the MMU off and
depends on: (i) the cache being clean before the copy (the factory's `table[0]` is
its `flush_cache_all()`, `E-267` — **not** on a CPU-SRAM clock being enabled:
there is no such gate), (ii) the alias `0x00000000 ≡ 0x10130000` being real (our
kernel already reads `0x101331CC`, so the high alias is readable; the low alias we
already write). If the block is entered with the wrong assumptions it will hang —
recoverable by a power cycle, exactly as now.

*Testable without a power cycle?* Yes: a hang is visible on the console and is
recovered by the owner's power cycle; and the **read-back check** below settles the
alias question before any jump is attempted.

### (b) Jump somewhere else (the ROM's real entry) — **not actionable**

*What it would require.* The address of the mask ROM's reset/boot entry. We do not
have it: the mask ROM is not in any artefact we hold, and the DDR blob we do have
is position-independent (it computes its own base at offset `0x000004`) and
contains no jump table into the ROM. `UNKNOWN`.

*Verdict.* Cannot be implemented from the evidence; would need the SoC's
documentation or a dump of the ROM (which we do not have and cannot obtain without
the vendor's tools).

### (c) Assert the soft reset and never release it — **does not work**

*What it would require.* Writing `CRU_SOFTRST0_CON = 0xD9FDFDC0` and stopping.

*Verdict.* `SOFTRST0`'s bit 0 is the **ARM core**, not the SoC (the factory's own
value `0xD9FDFDC0` names the blocks it resets; `E-248` notes that `mach/cru.h`
ends at `CRU_SOFTRST2_CON = 0x74` — there is no global-reset register in the CRU).
Holding the ARM core in reset does not restart the SoC; it just kills the core.
`VERIFIED` for the register's scope, `INFERRED` for the outcome. **Rejected** —
though it is a useful *ingredient* of a variant of (a): assert the ARM-core reset
and let the **hardware** fetch the reset vector at physical `0x00000000`, which is
where our installed stub lives.

### (d) The variant that is most likely to be the factory's real mechanism

**Assert `SOFTRST0` (ARM core) and let the core restart at its reset vector,
physical `0x00000000`, where we have installed the factory's stub.** The factory's
own code does the equivalent (`mov pc,#0` after the release). Whether the SoC
routes a soft reset of the ARM core to `0x00000000` automatically is `UNKNOWN`
from our binaries — the only ARM-core reset vector we can see is the factory's
`mov pc,#0`.

### (e) The watchdog — unchanged

`E-248` rejected it: its base `0x2004C000` is a plain tree value that nothing on
this board corroborates, and whether a watchdog reset preserves the boot-mode flag
is unknown. **This analysis does not change that.**

### The one measurement that would settle (a) vs (b) vs (d)

**Before attempting any jump, our kernel should read back what it wrote and what is
already at physical zero, and print it:**

1. write `0x1888AAFF` to physical `0x000031CC`;
2. read back **physical `0x000031CC`** and **physical `0x101331CC`** and print both;
   if they differ, the write did not land or the alias is wrong — *that* is the
   first thing to know (there is **no** CPU-SRAM clock that could be off,
   `E-267`);
3. read the **8 words at physical `0x00000000`** and print them.

Step 3 alone decides the whole question:

* if they are `0xE3510000 …` (`cmp r1,#0` — the factory's clock helper, i.e. the
  factory's block is still there from an earlier factory boot) → the address-zero
  landing site is the **CPU SRAM**, and the ROM is *not* at zero → option (a);
* if they are all zero → the `udf #0` → self-vectoring-exception hypothesis is
  confirmed, and option (a) is mandatory;
* if they are anything else (e.g. a ROM signature) → the ROM *is* mapped at zero
  and option (b) deserves a second look.

This measurement needs no jump, no reset and no power cycle.

---

## FQ4 — The three addresses of "the boot reason", reconciled

| address | what it is | who touches it |
|---|---|---|
| `0x000031CC` (virtual `0xFEF031CC`) | the **CPU-SRAM word** `reboot_reason` | written by the factory kernel (`0x039FE0`) and by us; the factory's `rk29_sram_init` copies its *initial* value from factory file `0x5177CC` |
| `0x101331CC` | **the same word**, through the always-on high alias (offset `0x31CC` into the CPU SRAM at `0x10130000`) | read by the factory's SRAM-resident routine (`0x516768`) and by us |
| `0x20038000` | **timer 0's counter** — a different word in a different block | written by the factory's SRAM-resident routine (`0x51685C`) and by us; read by the loader (`0x00C6C`) and compared with `0x1888AAFF` (`0x18D28`) |

⇒ The chain is **CPU SRAM → timer 0 → loader**. There is no alias between
`0xFEF031CC` and `0x20038000`; `E-254`'s "two windows onto the same word" is
**refuted**, and `E-248`'s "two aliases" (`0x000031CC` / `0x101331CC`) is
**confirmed**.

⇒ **Is the loader's word at `0x20038000` timer 0's control register, or a separate
always-on word?** It is **timer 0's counter** (iomap row virtual `0xFED38000` →
physical `0x20038000`, factory file `0x01E908`; the tree's `RK29_TIMER0_PHYS`).
The factory writes `+0x08 ← 0` and `+0x00 ← reason`; the loader reads `+0x00` and,
when the value changes, clears `+0x08`. Whatever the register's exact names, the
**contract** is unambiguous and our kernel implements it exactly. `VERIFIED`.

---

## FQ5 — Could the missing clock gating have caused the silent hang?

**No — not on its own.** See §Q3: if the soft reset had completed, the ROM's DDR
blob would have printed *"Loader DDR Init Version 2.06"* within half a second
(its own string at blob offset `0x0B30`; it initialises the console UART at
`0x20060000` itself, blob offsets `0x0BC8`–`0x0C00`, and the port is the same
`0x20060000` the loader uses — `E-223`). We saw **nothing at all**, so the ROM's
DDR initialiser never ran.

The gating is nonetheless a **real difference** that must be closed: the factory
gates 25 clock/reset registers (Q3) and then re-enables what it needs from inside
the CPU SRAM. Our kernel does neither. `VERIFIED`.

---

## 6. The corrected hand-over, as an ordered list of writes

Physical addresses and values, exactly as the factory performs them. Phases 0 and 1
are the factory's; phase 2 is the factory's SRAM-resident routine. **Everything in
phase 0 and phase 1 is missing from our kernel today.**

**Phase 0 — boot-time preparation (the factory does this in `rk29_sram_init`,
factory file `0x005950`; we must do it too, before the first hand-over)**

0. clean the caches — the factory calls hook-table entry `[0]` of `0xC0920328`
   (factory file `0x005980`), which is its **`flush_cache_all()`** (`VERIFIED`,
   `E-267`). **There is no CPU-SRAM clock to enable**: the hypothesis that entry
   `[0]` was a clock-enable step is **refuted** — the CRU has no CPU-SRAM gate,
   and the factory copies into the SRAM before it configures any clock
1. physical `0x00000000` .. `0x00002FFF` ← 0 (12 KiB)
2. physical `0x00000000` .. `0x000025FF` ← factory code block (0x2600 bytes,
   factory file `0x515000`)
3. physical `0x00003000` .. `0x00003FFF` ← 0 (4 KiB)
4. physical `0x00003000` .. `0x00003227` ← factory data block (0x228 bytes,
   factory file `0x517600`)

**Phase 1 — the hand-over (the factory's `rk29_arch_reset`, factory file `0x039F80`)**

5.  physical `0x000031CC` ← `0x1888AAFF` (the boot reason) — factory file `0x039FE0`
6.  physical `0x200080DC` (GRF+0xDC) ← `6` (boot mode "USB") — factory file `0x03A020`
7.  `cpsid i` ; `cpsid f` — factory file `0x03A024`/`0x03A028`
8.  physical `0x20008058` `&= ~0xC0` — `0x03A060`
9.  physical `0x20083004` `&= ~0x8` — `0x03A06C`
10. physical `0x20050000` .. `0x2005003F` ← 0 — `0x03A078`
11. physical `0x20000010` `&= ~0x0C` — `0x03A080`
12. physical `0x20000010` `&= ~0x30` — `0x03A0A4`
13. physical `0x2000005C` ← `0` — `0x03A0C8`
14. physical `0x20000060` ← `0` — `0x03A0D0`
15. physical `0x20000064` ← `0` — `0x03A0D8`
16. physical `0x20000068` ← `0` — `0x03A0E0`
17. physical `0x20000068` ← `0x00012802` — `0x03A12C`
18. physical `0x20004010` `&= ~0x10` ; poll `0x2000401C` until bit 4 reads 0 — `0x03A14C`
19. physical `0x20004010` `&= ~0x20` ; poll `0x2000401C` until bit 5 reads 0 — `0x03A17C`
20. physical `0x20004010` `&= ~0x40` ; poll `0x2000401C` until bit 6 reads 0 — `0x03A1AC`
21. physical `0x20000068` ← `0` — `0x03A1D8`
22. physical `0x2000002C` ← `(old & ~0x1FF) | 0x1C` — `0x03A204`
23. physical `0x20000030` ← `(old & ~0xFC0003) | 0x5C0000` — `0x03A21C`
24. physical `0x20000034` ← `(old & ~0x3FC007) | 0x200000` — `0x03A234`
25. physical `0x200080C0` `&= ~0x200000` — `0x03A244`
26. physical `0x200080BC` `&= ~0x200` — `0x03A250`
27. physical `0x15000000` ← `0` — `0x03A260`
28. physical `0x10100000` ← `0` — `0x03A268`
29. physical `0x10121C0C` ← `0` — `0x03A274`
30. physical `0x10121C18` ← `0` — `0x03A278`
31. physical `0x10121C1C` ← `0x200` — `0x03A280`
32. call hook-table entry `[0]` of `0xC0920328` — `0x03A290`
33. call hook-table entry `[1]` of `0xC0920328` — `0x03A298`
34. call the CPU-SRAM reset routine at physical `0x10131760` — `0x03A2A0`

**Phase 2 — inside the CPU-SRAM reset routine (factory file `0x516760`–`0x51688C`)**

35. reason ← physical `0x101331CC` — `0x516768`
36. SCTLR: clear bits 0 (MMU), 13 (vector), 12 (I-cache), 2 (D-cache), 11 (branch
    prediction), 28 (TEX remap) — `0x51676C`–`0x516788`
37. `mcr p15,0,r3,c8,c7,0` (TLB invalidate) ; `mcr p15,0,r3,c7,c5,6` (BTC invalidate)
    — `0x516790`/`0x516794`
38. `dsb sy` ; `isb sy` — `0x516798`/`0x51679C`
39. physical `0x20000074` (CRU+0x74) ← `0x00019A00` ; `dsb` ; 130 spins — `0x5167C0`
40. physical `0x20000074` ← `0xFFFFFFFF` ; `0x20000070` ← `0xFFFFFFFF` ;
    `0x2000006C` ← `0xD9FDFDC0` ; `dsb` ; 1300 spins — `0x5167E8`–`0x516800`
41. physical `0x2000006C` ← `0` ; `0x20000070` ← `0` ; `0x20000074` ← `0x00019A00` ;
    `dsb` ; 130 spins — `0x516810`–`0x516830`
42. physical `0x20000074` ← `0` ; `dsb` ; 130 spins — `0x516838`–`0x51684C`
43. if reason ≠ 0: physical `0x20038008` ← `0` ; `0x20038000` ← reason — `0x516858`/`0x51685C`
44. `dsb sy` ; `isb sy` ; `mov pc, #0` — `0x516880`–`0x516888`

**Our kernel today implements steps 5–7, 39–44 and the equivalent of 43 — but not
steps 1–4 (the CPU-SRAM stub), not steps 8–34 (the clock gating), and it enters
step 44 from DRAM instead of from the SRAM.** The fix, in order of importance:

1. **install the factory's CPU-SRAM code and data blocks** (steps 1–4) — this is
   the difference that explains a total silence;
2. **perform the clock gating** (steps 8–34) — a real difference, and the factory
   reaches the reset routine only through the SRAM;
3. **call the factory's SRAM-resident reset routine** instead of re-implementing
   the tail in Rust, so that the MMU-off context, the aliasing and the `mov pc,#0`
   are the factory's own;
4. **read back the reason** and refuse to jump if `0x101331CC` ≠ `0x1888AAFF`
   (today the `if reason != 0` guard silently degrades into "no hand-over").

---

## 7. What remains UNKNOWN, and what would settle it

| # | question | why it is open | the measurement |
|---|---|---|---|
| 1 | What executes at physical `0x00000000` after a reset on this board — the mask ROM's entry, or the CPU SRAM's content? | the mask ROM is not in any artefact we hold; the DDR blob is position-independent and contains no entry into the ROM | our kernel reads and prints the 8 words at physical `0x00000000` and at `0x10130000`. Zeros ⇒ the `udf #0`/self-vector hypothesis is confirmed; the factory's `cmp r1,#0` ⇒ the factory's block is still resident and address zero is the CPU SRAM; anything else ⇒ the ROM may be there |
| 2 | Is `0x000031CC` really the same word as `0x101331CC`? | deduced from the 2026-11-08 live success, not measured directly | the kernel writes `0x1888AAFF` to `0x000031CC`, then reads back `0x000031CC` **and** `0x101331CC` and prints both. Two equal values confirm the alias; two different values mean the write never landed — there is **no** CPU-SRAM clock that could be off (`E-267`) — and then the timer-0 handoff would also be skipped |
| 3 | What does the ROM do with `GRF+0xDC`, and what does `6` mean to it? | only the mask ROM can answer; the loader never reads the register | set `GRF+0xDC = 6`, do the hand-over, and watch **which** loader comes up: the USB loader (`rk29usbplug`) or the flash loader (`FlashBoot`, which prints `Start RockUsb...` / `Starting kernel...@0x60408000`). The two banners are unmistakable |
| 4 | Does the ARM core's soft reset fetch its vector from `0x00000000` automatically? | the factory's code reaches address zero with an explicit `mov pc,#0`; whether the hardware does the same on a reset is not visible in any binary we have | after installing the stub, assert `SOFTRST0` and observe whether the core restarts into it (the stub can write a marker to the UART) |
| 5 | Does the soft-reset pulse clear timer 0? | the factory writes timer 0 *after* the release, our kernel also writes it after the release — so both orders agree, and the question does not arise for us | none needed |
| 6 | Is the "always-on" window `0x10100000`+ really always-on across a **power** cycle? | the boot reason only has to survive a *warm* reset; the factory's whole design puts it in the CPU SRAM for that reason | already settled by the 2026-11-08 live session for the warm case; the cold case does not matter for this hand-over |

**Resolved since this note was written (2026-11-10, `E-267`):** entry `[0]` of
`0xC0920328` — the factory's call *before* the CPU-SRAM copy — is its
**`flush_cache_all()`**. The table is the factory's **cache/MMU-maintenance hook
table**, not a clock table, and there is **no** CPU-SRAM clock gate at all, so
nothing had to be enabled before the copy. The remaining question was therefore
not "which clock does entry `[0]` touch?" but "is the cache clean when the copy
happens?" — and the fix cleans it, before the copy, in the factory's order.

---

## 8. Claim table

| # | claim | label | evidence |
|---|---|---|---|
| 1 | the factory's iomap maps virtual `0xFEF00000` → physical `0x00000000` (1 MiB) | VERIFIED | row at factory file `0x01EA94`; `create_mapping` computes `phys = entry[1] << 12` (files `0x0040F4`/`0x00419C`/`0x0041A0`) |
| 2 | ⇒ virtual `0xFEF031CC` = physical `0x000031CC` | VERIFIED | (1) + the store at factory file `0x039FE0` |
| 3 | the loader reads the boot reason at physical `0x20038000` and compares it with `0x1888AAFF` | VERIFIED | loader files `0x00C6C`, `0x00C78`, `0x18D1C`–`0x18D40`, pool `0x1128`, `0x18E54` |
| 4 | `0x20038000` is **timer 0's counter** (not a separate always-on word) | VERIFIED | iomap row virtual `0xFED38000` → physical `0x20038000`, factory file `0x01E908`; the factory's writes at `0x516858`/`0x51685C` |
| 5 | the factory's boot reason and the loader's boot reason are **different words**, bridged by timer 0 | VERIFIED | (2), (3), (4) |
| 6 | `E-254`'s "the factory's data table lists `0xFEF031CC` and `0x20038000` side by side ⇒ two windows onto the same word" is **refuted** | VERIFIED | the table in question is the literal pool of the SRAM reset routine (factory file `0x516890`–`0x5168A0`) |
| 7 | physical `0x000031CC` and physical `0x101331CC` are the same CPU-SRAM word (two aliases) | INFERRED | the factory's live success (`Loader flag is ture`, 2026-11-08) + the constant `0x11230000` = `0x10130000 − 0xFEF00000`; corroborated by the factory calling the routine at `0x10131760` = `0x10130000 + 0x1760` |
| 8 | the factory's reset **releases** the soft reset and then jumps to `0` | VERIFIED | factory file `0x516810`–`0x516888` (Q2) |
| 9 | the factory's cleanup block matches our module instruction for instruction, and it *disables* rather than flushes the caches | VERIFIED | factory file `0x51676C`–`0x51679C` vs `firmware/kernel/src/loader_reboot.rs` `jump_to_reset_vector` |
| 10 | the factory gates 25 clock/reset registers before the reset; our kernel gates none | VERIFIED | factory file `0x03A030`–`0x03A284` (Q3 table) |
| 11 | the factory installs a 0x2600-byte code block and a 0x228-byte data block in the CPU SRAM at every boot (its only caller is `machine_rk29_mapio`, factory file `0x06410`) | VERIFIED | `rk29_sram_init`, factory file `0x005950`–`0x005A14` (FQ2) |
| 12 | our kernel installs nothing at physical `0x00000000` | VERIFIED | `firmware/kernel/src/loader_reboot.rs` — the only CPU-SRAM write is the single word at `0x000031CC` |
| 13 | ⇒ our `mov pc,#0` executed uninitialised/foreign memory; zeros ⇒ `udf #0` ⇒ (MMU off ⇒ vectors at `0x00000000`) an endless exception loop with no output | HYPOTHESIS | (11)+(12)+ the symptom; confirmed or refuted by the read-back measurement in FQ3 |
| 14 | the boot-mode register is **GRF+0xDC** = physical `0x200080DC`, value 6 | VERIFIED | the store `str r3,[r2,#-0xF23]` with `r2 = 0xFED08FFF` at factory file `0x03A020` ⇒ `0xFED080DC`; iomap row ⇒ `0x200080DC` |
| 15 | `E-248`'s "GRF, not CRU" is **confirmed**; `E-205`/`LOADER-ENTRY.md` §1.3's "`0xFED000DC`, the CRU boot-mode register" is **refuted** | VERIFIED | (14) |
| 16 | the loader blob contains **no** reference to `0x200080DC` / `0x200000DC` / `0xFED080DC` / `0xFED000DC` | VERIFIED | exhaustive u32 scan of 111 104 bytes |
| 17 | what mode 6 means to the mask ROM | UNKNOWN | the ROM is not in our hands; the DDR blob reads the GRF only at `+0xB8` and `+0x58` |
| 18 | **RockUsb is reached via the timer-0 magic, not via the boot-mode register** | VERIFIED (log) / INFERRED (conclusion) | the 2026-11-08 live log: `Loader flag is ture` precedes `Start RockUsb...`, and that line is printed only when the loader reads `0x1888AAFF` from timer 0 |
| 19 | the boot-reason word is **consumed**: the loader overwrites `0x20038000` with `1`, and rewrites it as `0xC3524200|code` on every start-up | VERIFIED | loader files `0x18D3C`–`0x18D40`, `0x18C00`–`0x18C24`; `research/boot/RESET-VERB-SEMANTICS.md` §3.2–§3.3 |
| 20 | our timer-0 handoff is byte-identical to the factory's | VERIFIED | `firmware/kernel/src/loader_reboot.rs` `reset_soc` vs factory file `0x516850`–`0x51685C` |
| 21 | physical `0x00000000` is writable RAM in the factory's own address map | VERIFIED | `rk29_sram_init` memsets and copies there through the iomap window |
| 22 | the mask ROM is **not** at `0x00000000` | INFERRED | (21); the ROM's own blob uses `0x1012xxxx` and `0x2000xxxx` only |
| 23 | the CPU SRAM's physical base is `0x10130000` | VERIFIED | the factory calls the routine at `0x10131760` = base + 0x1760 (factory file `0x03A2A0`), and the constant `0x11230000` = `0x10130000 − 0xFEF00000` |

---

## 9. Reproduction

```sh
# factory kernel
python3 tools/kernel-recover/disasm.py C040D950 0x180      # rk29_sram_init
python3 tools/kernel-recover/disasm.py C0441F80 0x120      # rk29_arch_reset
python3 tools/kernel-recover/disasm.py C091E760 0x140      # the SRAM-resident reset routine
python3 tools/kernel-recover/disasm.py C040BF60 0x160      # create_mapping (iomap semantics)

# the loader blob (flat: every address is a file offset)
python3 - <<'PY'
import capstone, struct, re
blob = open('/Users/egorich/backups/2026-11-09-images-and-captures/loader-out/FlashBoot.dec.bin','rb').read()
md = capstone.Cs(capstone.CS_ARCH_ARM, capstone.CS_MODE_ARM); md.skipdata = True
for i in md.disasm(blob[0x18d10:0x18d4c], 0x18d10):
    print(f"{i.address:06x} {i.bytes.hex():<10} {i.mnemonic:<8} {i.op_str}")
PY
```
