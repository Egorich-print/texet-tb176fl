# The factory's CPU-SRAM reset stub, reconstructed — and how to make it run with the MMU off

**Date:** 2026-11-11 · **Board:** teXet TB-176FL (Rockchip RK2906, Cortex-A8 / ARMv7-A) ·
**Subject:** `firmware/kernel/data/factory_sram_stub.bin` — the factory kernel's own
"CPU-SRAM reset stub", which our kernel copies into the always-on CPU SRAM and
then enters at physical `0x1013_1760`.

**Why this note exists.** The hand-over failed on 2026-11-11 with
`EXCEPTION slot=4 pc=0xc025c106 cpsr=0x3500a300` and the board dead
(`docs/MISSION-STATE.md` §44.5). The working hypothesis was that the stub reads
through the factory's **virtual** addresses and that our MMU-less kernel has no
mapping for them. This note reconstructs the stub byte by byte, proves which
accesses are virtual-only, and produces a **byte-exact** patch that removes the
MMU dependency — or proves that no patch is possible and says so.

**Method.** `tools/kernel-recover/analyze_sram_stub.py` (new, in this commit's
tree) — capstone 5.0.7, **ARM mode** (32-bit; the entry point `0x1013_1760` has
bit 0 clear, so the stub is ARM code, not Thumb), recursive-descent reachability
from the two entry points, PC-relative literal resolution, and translation of
every `0xFExxxxxx` literal through the factory's own iomap tables read out of
`/tmp/texet-work/kernel_0.Image`. **No hardware was touched, no cargo was run.**

**Labels** (the project's convention, from `LOADER-HANDOVER-FAILURE.md`):
`VERIFIED` = read out of the bytes or computed over them ·
`INFERRED` = follows from the bytes plus one premise that is not itself verified here ·
`HYPOTHESIS` = plausible, not proven · `UNKNOWN` = the bytes do not decide it.

---

## 0. The short answer

1. **The reset routine at block offset `0x1760` is already MMU-off-safe.**
   `VERIFIED`. It makes **no call** — it is 62 straight-line instructions — and its
   only virtual literal, `0xfef031cc` (file offset `0x1894`), is used in the
   factory's *virtual + physical* trick: `ldr r1, [r2, r3]` with
   `r2 = 0xFEF031CC`, `r3 = 0x11230000` ⇒ the address **`0x1013_31CC`**, which is
   a *physical* address. The literal pool value `0x11230000` is
   `0x1013_0000 − 0xFEF0_0000` — a **delta**, not an address. Nothing in the
   routine dereferences a virtual address.

2. **The fault is in the code the routine jumps to last.** `VERIFIED`.
   The routine's last instruction is `mov pc, #0` (block offset `0x1888`), i.e. a
   branch to physical `0x0000_0000` — which is exactly where the code block was
   copied. Block offset `0` is the factory's **CRU clock-gate helper**, and its
   only memory access goes through the literal `0xFED0_4FFF` (file offset `0x54`)
   — a **virtual** address. With the MMU off, `0xFED0_4010` and `0xFED0_401C`
   are unmapped ⇒ **Data Abort**.

3. **A byte-exact patch exists and is four bytes long for the code that actually
   runs.** `VERIFIED`. Change the literal at **file offset `0x54`** from
   `0xFED0_4FFF` to `0x2000_4FFF` (`ff 4f d0 fe` → `ff 4f 00 20`). The factory's
   *masked-pointer* arithmetic survives the translation exactly, because
   `0xFED0_4FFF` and `0x2000_4FFF` have identical low 28 bits:
   `[r3, #-0xfef]` still lands on `0x2000_4010` and `[r2, #-0xfe3]` still lands on
   `0x2000_401C` — the CRU clock-gate control and status registers, which the
   factory itself polls at exactly those physical addresses
   (`research/boot/LOADER-HANDOVER-FIX.md` §1.7 rows 16/18/20).

4. **A full-block patch is 74 four-byte edits** (67 in the code block, 7 in the
   data block's device table) and is mechanical: the factory's iomap is a pure
   affine map with equal window sizes, so *every* literal + offset translates
   exactly. **One literal must not be translated**: the reset routine's
   `0xfef031cc` at file offset `0x1894`, because it is an *addend* paired with
   `0x11230000`, not an address.

5. **The "set up a flat identity MMU mapping" alternative is not viable.**
   `VERIFIED`. The stub **disables the MMU itself** (`bic r3, r3, #1` at block
   offset `0x1770`, written back at `0x1788`) and never re-enables it — so any
   continuation after `mov pc, #0` runs with the MMU off *whatever we do before
   the call*. A page-table mapping would also have to survive the SoC soft reset
   the stub performs, and the page tables live in DRAM.

6. **The observed `pc=0xc025c106` is not what a clean virtual-read fault
   produces.** `VERIFIED`. `0xc025c106` is **2 mod 4** — not a legal ARM
   instruction address — and the eighth image's handler printed **no `insn=`
   line**, which it prints whenever `pc < 0x1000_0000`. Every address the stub
   could fault at is `< 0x1000_0000`. See §6.

7. **One latent bug in the ninth image's diagnostics:** `data_fault_address()` is
   gated on `SCTLR.V` (bit 13), and **the stub clears bit 13 itself** at block
   offset `0x1774`. A fault *inside* the stub will therefore print **no `dfar=`
   line at all**. See §6.4.

---

## 1. The artefact and the map

| | |
|---|---|
| file | `firmware/kernel/data/factory_sram_stub.bin` — 10 280 bytes |
| sha256 | `6c22e503d8e2391debb68ab9c728a86ce65ef6eb0b887ac95886c973d0d3b4ef` |
| part 1 | **code block**, `0x2600` bytes, file offset `0x0000` → physical **`0x0000_0000`** |
| part 2 | **data block**, `0x228` bytes, file offset `0x2600` → physical **`0x0000_3000`** |
| entry | the reset routine at **block offset `0x1760`**, entered at physical **`0x1013_1760`** |

`VERIFIED` (provenance file; the destinations are the factory's own
`rk29_sram_init`: `memcpy(0xFEF00000, 0xC091D000, 0x2600)` and
`memcpy(0xFEF03000, 0xC091F600, 0x228)`, translated through the factory's iomap
row *virtual `0xFEF0_0000` → PFN 0* ⇒ *physical `0x0000_0000`*).

### 1.1 The factory's iomap — the translation table used below

`VERIFIED` — 24 rows of `{vaddr, phys_pfn, size, section}` at factory file offset
`0x01E908`, plus the one-row CPU-SRAM table at `0x01EA94`. The physical base is
`phys_pfn << 12` and the window size is preserved, so the map is **affine**:

| virtual | physical | size | what |
|---|---|---|---|
| `0xFEB2_C000` | `0x1012_C000` | 4 KiB | always-on |
| `0xFEB2_E000` | `0x1012_E000` | 4 KiB | always-on (ends at `0x1012_FFFF`) |
| `0xFEB0_C000` | `0x1010_C000` | 16 KiB | always-on |
| `0xFEB2_4000` | `0x1012_4000` | 16 KiB | always-on (the mask-ROM DDR blob writes this) |
| `0xFED0_0000` | `0x2000_0000` | 4 KiB | **CRU** |
| `0xFED0_4000` | `0x2000_4000` | 4 KiB | **CRU clock-gate block** |
| `0xFED0_8000` | `0x2000_8000` | 16 KiB | **GRF** |
| `0xFED3_4000` | `0x2003_4000` | 16 KiB | PMU / clock |
| `0xFED3_8000` | `0x2003_8000` | 8 KiB | **timer 0** |
| `0xFED3_A000` | `0x2003_A000` | 8 KiB | the loader's tick timer |
| `0xFED3_C000` | `0x2003_C000` | 8 KiB | GPIO4 |
| `0xFED3_E000` | `0x2003_E000` | 8 KiB | GPIO6 |
| `0xFED4_4000` | `0x2004_4000` | 16 KiB | — |
| `0xFED4_8000` | `0x2004_8000` | 16 KiB | — |
| `0xFED5_0000` | `0x2005_0000` | 16 KiB | — |
| `0xFED5_C000` | `0x2005_C000` | 16 KiB | **PMU** |
| `0xFED6_0000` | `0x2006_0000` | 4 KiB | **UART console** |
| `0xFED7_0000` | `0x2007_0000` | 16 KiB | — |
| `0xFED7_4000` | `0x2007_4000` | 16 KiB | — |
| `0xFED8_0000` | `0x2008_0000` | 16 KiB | — |
| `0xFED8_4000` | `0x2008_4000` | 16 KiB | — |
| `0xFED8_8000` | `0x2008_8000` | 16 KiB | — |
| `0xFED8_C000` | `0x2008_C000` | 16 KiB | — |
| `0xFEC0_0000` | `0x1050_0000` | 16 KiB | — |
| `0xFEF0_0000` | **`0x0000_0000`** | **1 MiB** | **CPU SRAM (low alias)** — the code and data blocks |

### 1.2 The block is a *library*, not a single routine

`VERIFIED`. The code block holds **25 call targets** (`bl` destinations) plus the
entry at offset 0 — a small always-on runtime: the CRU clock-gate helpers, the
DDR-controller configuration, the DRAM-timing calculator, the UART `putchar`,
and the reset routine. The **data block** is its data: a `printf`-format string
table (data `+0x54`), the **DDR3 timing table** (data `+0xBC`..`+0x1C8`), the
**DRAM base-address table** (data `+0x1D0`..`+0x1E8`: `0x78, 0x7C, 0x80, 0x84,
0x88, 0x8C, 0x90`) and the **device base table** (data `+0x1EC`..`+0x204`).

`INFERRED` (from the contents): the block is meant to keep running **after** the
SoC reset, from the always-on SRAM, where DRAM is gone. That is exactly the
scenario our hand-over creates — and exactly the scenario in which the factory's
**virtual** addresses are a problem, because the factory's MMU is gone by then.

---

## 2. The two entry points, reconstructed

### 2.1 The reset routine — block offset `0x1760`, entered at `0x1013_1760`

`VERIFIED` — disassembled from the blob: 62 instructions of code, **no `bl`**
(the gaps between them are `nop` padding).

```asm
; block offset (file offset) — physical address when executed at 0x1013_1760
01760  e59f3128  ldr      r3, [pc, #0x128]
01764  e59f2128  ldr      r2, [pc, #0x128]
01768  e7921003  ldr      r1, [r2, r3]
0176c  ee113f10  mrc      p15, #0, r3, c1, c0, #0
01770  e3c33001  bic      r3, r3, #1
01774  e3c33a02  bic      r3, r3, #0x2000
01778  e3c33a01  bic      r3, r3, #0x1000
0177c  e3c33004  bic      r3, r3, #4
01780  e3c33b02  bic      r3, r3, #0x800
01784  e3c33201  bic      r3, r3, #0x10000000
01788  ee013f10  mcr      p15, #0, r3, c1, c0, #0
0178c  e3a03000  mov      r3, #0
01790  ee083f17  mcr      p15, #0, r3, c8, c7, #0
01794  ee073fd5  mcr      p15, #0, r3, c7, c5, #6
01798  f57ff04f  dsb      sy
0179c  f57ff06f  isb      sy
017a0  ea000006  b        #0x17c0
017a4  e320f000  nop      
017a8  e320f000  nop      
017ac  e320f000  nop      
017b0  e320f000  nop      
017b4  e320f000  nop      
017b8  e320f000  nop      
017bc  e320f000  nop      
017c0  e59f20d0  ldr      r2, [pc, #0xd0]
017c4  e3a03202  mov      r3, #0x20000000
017c8  e5832074  str      r2, [r3, #0x74]
017cc  f57ff04f  dsb      sy
017d0  e3a03082  mov      r3, #0x82
017d4  eaffffff  b        #0x17d8
017d8  e2533001  subs     r3, r3, #1
017dc  1afffffd  bne      #0x17d8
017e0  e3a03202  mov      r3, #0x20000000
017e4  e3e02000  mvn      r2, #0
017e8  e5832074  str      r2, [r3, #0x74]
017ec  e5832070  str      r2, [r3, #0x70]
017f0  e59f20a4  ldr      r2, [pc, #0xa4]
017f4  e583206c  str      r2, [r3, #0x6c]
017f8  f57ff04f  dsb      sy
017fc  e3003514  movw     r3, #0x514
01800  eaffffff  b        #0x1804
01804  e2533001  subs     r3, r3, #1
01808  1afffffd  bne      #0x1804
0180c  e3a02202  mov      r2, #0x20000000
01810  e582306c  str      r3, [r2, #0x6c]
01814  e5823070  str      r3, [r2, #0x70]
01818  e59f3078  ldr      r3, [pc, #0x78]
0181c  e5823074  str      r3, [r2, #0x74]
01820  f57ff04f  dsb      sy
01824  e3a03082  mov      r3, #0x82
01828  eaffffff  b        #0x182c
0182c  e2533001  subs     r3, r3, #1
01830  1afffffd  bne      #0x182c
01834  e3a02202  mov      r2, #0x20000000
01838  e5823074  str      r3, [r2, #0x74]
0183c  f57ff04f  dsb      sy
01840  e3a03082  mov      r3, #0x82
01844  eaffffff  b        #0x1848
01848  e2533001  subs     r3, r3, #1
0184c  1afffffd  bne      #0x1848
01850  e3510000  cmp      r1, #0
01854  159f2044  ldrne    r2, [pc, #0x44]
01858  15823008  strne    r3, [r2, #8]
0185c  15821000  strne    r1, [r2]
01860  ea000006  b        #0x1880
01864  e320f000  nop      
01868  e320f000  nop      
0186c  e320f000  nop      
01870  e320f000  nop      
01874  e320f000  nop      
01878  e320f000  nop      
0187c  e320f000  nop      
01880  f57ff04f  dsb      sy
01884  f57ff06f  isb      sy
01888  e3a0f000  mov      pc, #0
0188c  eafffffe  b        #0x188c            ; (padding / literal-pool guard)
```

**Every address this routine touches is physical.** `VERIFIED`:

| what | how | physical |
|---|---|---|
| the boot reason | `0xFEF031CC + 0x11230000` | `0x1013_31CC` |
| the CRU | `mov r3, #0x20000000` | `0x2000_0000` |
| timer 0 | literal `0x20038000` | `0x2003_8000` |

The only "virtual-looking" literal, `0xfef031cc`, is **never dereferenced** — it
is added to `0x11230000`, and the sum is a physical address. The arithmetic is
the identity the factory uses everywhere: `0x11230000 = 0x1013_0000 − 0xFEF0_0000`.

**⇒ The reset routine needs no patch.** `VERIFIED`.

### 2.2 The code at block offset `0` — what `mov pc, #0` reaches

`VERIFIED`. The code block starts at physical `0x0000_0000`, so `mov pc, #0`
branches to block offset 0. That is the factory's **CRU clock-gate helper**:

```asm
; block offset — instruction word — instruction
00000  e3510000  cmp      r1, #0
00004  13a0c001  movne    ip, #1
00008  03a0c001  moveq    ip, #1
0000c  159f3040  ldrne    r3, [pc, #0x40]
00010  059f303c  ldreq    r3, [pc, #0x3c]
00014  15132fef  ldrne    r2, [r3, #-0xfef]
00018  05132fef  ldreq    r2, [r3, #-0xfef]
0001c  11c2201c  bicne    r2, r2, ip, lsl r0
00020  0182201c  orreq    r2, r2, ip, lsl r0
00024  e5032fef  str      r2, [r3, #-0xfef]
00028  f57ff04f  dsb      sy
0002c  e3a03001  mov      r3, #1
00030  e59f201c  ldr      r2, [pc, #0x1c]
00034  e1a00013  lsl      r0, r3, r0
00038  e5123fe3  ldr      r3, [r2, #-0xfe3]
0003c  e1100003  tst      r0, r3
00040  13a03000  movne    r3, #0
00044  03a03001  moveq    r3, #1
00048  e1530001  cmp      r3, r1
0004c  1afffff9  bne      #0x38
00050  e12fff1e  bx       lr
```

**What it does.** `r0` = a clock-gate id, `r1` = the wanted state
(`0` ⇒ enable, `≠0` ⇒ disable). It sets or clears bit `r0` in the clock-gate
**control** register and then polls the clock-gate **status** register until the
bit reads the wanted state.

**The masked-pointer form.** The literal is `0xFED0_4FFF`, i.e. the window base
`0xFED0_4000` with the low 12 bits all ones. The two negative offsets then walk
*back* into the window:

| offset | virtual | physical (the factory's own iomap) |
|---|---|---|
| `-0xFEF` | `0xFED0_4010` | `0x2000_4010` — the clock-gate **control** register |
| `-0xFE3` | `0xFED0_401C` | `0x2000_401C` — the clock-gate **status** register |

`CORROBORATED` independently: the factory's own clock-gating sequence writes
`0x2000_4010` and polls `0x2000_401C`
(`research/boot/LOADER-HANDOVER-FIX.md` §1.7, rows 15–20, factory files
`0x03A14C`–`0x03A1C0`). The two windows are the same registers seen through two
address spaces.

**With the MMU off, `0xFED0_4010` and `0xFED0_401C` are unmapped** ⇒ the
instruction at block offset `0x14`/`0x18`/`0x38` raises a **Data Abort**.
`VERIFIED` (the iomap has no row covering `0xFED0_4010` when the MMU is off, and
`0xFE00_0000`-`0xFFFF_FFFF` is the unmapped region of the ARMv7 map).

### 2.3 The other functions that touch virtual addresses

`VERIFIED` — the block's 25 call targets, named by what they do:

| block offset | what it is | virtual literals it uses |
|---|---|---|
| `0x0000` | **CRU clock-gate set + status poll** (the entry) | `0xFED0_4FFF` |
| `0x0058` | delay: read the word at the data window, multiply by `r0`, spin | `0xFEF0_3000` |
| `0x007c` | **DDR3 timing calculator** (the big one, 266 instructions) | `0xFED0_0000`, `0xFEF0_3000` |
| `0x03D0` | **DDR-controller configuration** (the always-on DDR block at `0x1012_4000`) | `0xFEB2_4000`, `0xFEF0_3000`, `0xFED0_0000` |
| `0x04C4` | **CRU/PMU clock + pin configuration** | `0xFED0_0000`, `0xFEB2_4000`, `0xFEF0_3000`, `0xFED0_8000` |
| `0x18C0` | **UART `putchar`** (writes `[ip,#-0xfff]` = the UART DR, polls `[ip,#-0xfeb]` = the LSR) | `0xFED0_0000`, `0xFED6_0FFF` |
| `0x1990` | UART helper (the `printf`-style formatter) | as above |
| `0x19D8` | UART helper | as above |
| `0x1D18` | **DRAM chip-select / base-address** helper (walks the data block's base table at `0xFEF0_31D0`) | `0xFEF0_31D0`, `0xFED0_8000` |
| `0x1E60` | **PMU / power-domain + pin-mux configuration** | `0xFED0_0000`, `0xFEF0_320C`, `0xFED0_8FFF`, `0xFED5_CFFF` |
| `0x1F0C` | PMU helper | `0xFED0_0000`, `0xFEF0_320C`, `0xFED5_CFFF` |
| `0x1F6C`…`0x220C` | PMU / GRF register helpers (nine of them) | `0xFED5_CFFF`, `0xFEF0_320C` |
| `0x25C8`…`0x25F8` | seven tiny leaf helpers (no virtual literal) | — |

`CORROBORATED` — the translation is not a guess: the PMU helper at `0x1E60`
computes `0xFED0_8FFF − 0xFA7 = 0xFED0_8058` = **GRF + 0x58**, the pin-mux
register the factory's clock-gating table row 1 names
(`LOADER-HANDOVER-FIX.md` §1.7 row 2, physical `0x2000_8058`); and the UART
helper computes `0xFED6_0FFF − 0xFFF = 0xFED6_0000` = the UART's data
register, physical `0x2006_0000` — the console UART this kernel itself drives.

**None of these is reachable from the reset routine.** `VERIFIED` — the routine
makes no call, and the entry function is a leaf.

---

## 3. The table of every virtual-address access

`VERIFIED` — every `0xFExxxxxx` literal in the code block and in the data block,
with the physical equivalent from the factory's own iomap. "Consumers" is the
set of code offsets that load the literal.

### 3.1 Code block

| pool (file offset) | value | physical | loaded by (block offsets) | what it is |
| `0x0054` | `0XFED04FFF` | `0x20004fff` | `0x000C`, `0x0010`, `0x0030` | the CRU clock-gate window (masked) — **the entry's only literal** |
| `0x0078` | `0XFEF03000` | `0x00003000` | `0x0058` | the data window |
| `0x03C4` | `0XFED00000` | `0x20000000` | `0x0098`, `0x00F8`, `0x0250`, `0x0288`, `0x02B0`, `0x031C`, `0x033C`, `0x0398` | the **CRU** |
| `0x03C8` | `0XFEF03000` | `0x00003000` | `0x009C`, `0x00FC`, `0x0158`, `0x0178`, `0x01A0`, `0x01B0`, `0x01CC`, `0x01DC`, `0x0200`, `0x0240`, `0x02E0`, `0x0334`, `0x0364` | the data window |
| `0x03CC` | `0XFED08000` | `0x20008000` | `0x036C` | the **GRF** |
| `0x04B4` | `0XFEB24000` | `0x10124000` | `0x03D0`, `0x0434` | the always-on DDR controller |
| `0x04B8` | `0XFEF03000` | `0x00003000` | `0x0404`, `0x044C` | the data window |
| `0x04C0` | `0XFED00000` | `0x20000000` | `0x0444`, `0x047C` | the **CRU** |
| `0x07C4` | `0XFED00000` | `0x20000000` | `0x04C4` | the **CRU** |
| `0x07C8` | `0XFEB24000` | `0x10124000` | `0x04CC`, `0x05F0`, `0x061C`, `0x0620`, `0x0648`, `0x0678`, `0x06E0`, `0x0768`, `0x0784` | the always-on DDR controller |
| `0x07CC` | `0XFEF03000` | `0x00003000` | `0x04F8`, `0x05C4`, `0x0608`, `0x062C`, `0x0644`, `0x0680`, `0x06E8`, `0x0748`, `0x0780` | the data window |
| `0x07D4` | `0XFED08000` | `0x20008000` | `0x06EC` | the **GRF** |
| `0x0988` | `0XFED00000` | `0x20000000` | `0x07D8`, `0x0880`, `0x0900`, `0x092C` | the **CRU** |
| `0x0994` | `0XFEF03000` | `0x00003000` | `0x0830`, `0x08DC`, `0x0904` | the data window |
| `0x099C` | `0XFEF00FFF` | `0x00000fff` | `0x085C` | masked end of the code block |
| `0x09A0` | `0XFEF01FFF` | `0x00001fff` | `0x0864` | masked end of the code block |
| `0x09A4` | `0XFEF02FFF` | `0x00002fff` | `0x086C` | masked end of the code block |
| `0x09A8` | `0XFEF03FFF` | `0x00003fff` | `0x0874` | masked end of the SRAM |
| `0x09AC` | `0XFEB24000` | `0x10124000` | `0x087C`, `0x0928` | the always-on DDR controller |
| `0x09B0` | `0XFED08000` | `0x20008000` | `0x0888` | the **GRF** |
| `0x0BAC` | `0XFEF03000` | `0x00003000` | `0x09B4`, `0x0AB8`, `0x0AD0`, `0x0B00`, `0x0B34`, `0x0B60` | the data window |
| `0x0BB0` | `0XFED00000` | `0x20000000` | `0x09B8`, `0x0AD8`, `0x0B30` | the **CRU** |
| `0x0BB4` | `0XFEB24000` | `0x10124000` | `0x09D8`, `0x0A20`, `0x0A6C` | the always-on DDR controller |
| `0x0BB8` | `0XFED08000` | `0x20008000` | `0x0B08` | the **GRF** |
| `0x1710` | `0XFED00000` | `0x20000000` | `0x0BBC`, `0x0C44`, `0x0C68`, `0x137C`, `0x167C` | the **CRU** |
| `0x171C` | `0XFEF03000` | `0x00003000` | `0x0C18`, `0x0C58`, `0x0C84`, `0x0CFC`, `0x0DE4`, `0x0EA8`, `0x0F28`, `0x1000`, `0x1088`, `0x109C`, `0x10B4`, `0x1120`, `0x11A8`, `0x1250`, `0x139C`, `0x1480` | the data window |
| `0x1724` | `0XFEF03FF8` | `0x00003ff8` | `0x1330` | the last word of the data window |
| `0x1728` | `0XFEF00FFF` | `0x00000fff` | `0x1338` | masked end of the code block |
| `0x1730` | `0XFEF01FFF` | `0x00001fff` | `0x134C` | masked end of the code block |
| `0x1734` | `0XFEF02FFF` | `0x00002fff` | `0x1358` | masked end of the code block |
| `0x1738` | `0XFEF03FFF` | `0x00003fff` | `0x1364` | masked end of the SRAM |
| `0x173C` | `0XFEB24000` | `0x10124000` | `0x1370`, `0x1484` | the always-on DDR controller |
| `0x1894` | `0XFEF031CC` | *(not translated — see §4.3)* | `0x1764` | the boot reason, **as an addend** (not translated) |
| `0x194C` | `0XFED00000` | `0x20000000` | `0x18C0` | the **CRU** (UART helper) |
| `0x1950` | `0XFED60FFF` | `0x20060fff` | `0x18C4` | the **UART** (masked) |
| `0x1AA4` | `0XFED04FFF` | `0x20004fff` | `0x1A20`, `0x1A78` | the CRU clock-gate window (masked) — the **same literal as `0x0054`** |
| `0x1AA8` | `0XFEF007D8` | `0x000007d8` | `0x1A38` | a pointer into the code block |
| `0x1AAC` | `0XFEF02328` | `0x00002328` | `0x1A4C` | a pointer into the code block |
| `0x1AB0` | `0XFEF01DDC` | `0x00001ddc` | `0x1A5C` | a pointer into the code block |
| `0x1AB4` | `0XFEF01D88` | `0x00001d88` | `0x1A70` | a pointer into the code block |
| `0x1AB8` | `0XFEF0247C` | `0x0000247c` | `0x1A80` | a pointer into the code block |
| `0x1ABC` | `0XFEF009B4` | `0x000009b4` | `0x1A90` | a pointer into the code block |
| `0x1CA8` | `0XFEF00BBC` | `0x00000bbc` | `0x1AE4` | a pointer into the code block |
| `0x1CAC` | `0XFEF007D8` | `0x000007d8` | `0x1BC4` | a pointer into the code block |
| `0x1CB0` | `0XFEF009B4` | `0x000009b4` | `0x1BCC` | a pointer into the code block |
| `0x1D10` | `0XFEF031D0` | `0x000031d0` | `0x1CCC`, `0x1CF0` | the **DRAM base table** (in the data block) |
| `0x1D14` | `0XFED08000` | `0x20008000` | `0x1CD4`, `0x1CF4` | the **GRF** |
| `0x1D84` | `0XFEF031D0` | `0x000031d0` | `0x1D30` | the **DRAM base table** |
| `0x1DD4` | `0XFEF031D0` | `0x000031d0` | `0x1DAC` | the **DRAM base table** |
| `0x1DD8` | `0XFED00000` | `0x20000000` | `0x1DB4` | the **CRU** |
| `0x1E3C` | `0XFED00000` | `0x20000000` | `0x1DDC` | the **CRU** |
| `0x1E40` | `0XFEF031D0` | `0x000031d0` | `0x1DE4` | the **DRAM base table** |
| `0x1EFC` | `0XFED00000` | `0x20000000` | `0x1E60` | the **CRU** (PMU helper) |
| `0x1F00` | `0XFEF0320C` | `0x0000320c` | `0x1E6C` | a word in the data block |
| `0x1F04` | `0XFED08FFF` | `0x20008fff` | `0x1E74` | the **GRF** (masked) |
| `0x1F08` | `0XFED5CFFF` | `0x2005cfff` | `0x1E8C` | the **PMU** (masked) |
| `0x1F4C` | `0XFEF0320C` | `0x0000320c` | `0x1F0C` | a word in the data block |
| `0x1F50` | `0XFED5CFFF` | `0x2005cfff` | `0x1F14` | the **PMU** (masked) |
| `0x1F54` | `0XFED00000` | `0x20000000` | `0x1F28` | the **CRU** |
| `0x1F68` | `0XFED5CFFF` | `0x2005cfff` | `0x1F58` | the **PMU** (masked) |
| `0x1F7C` | `0XFED5CFFF` | `0x2005cfff` | `0x1F6C` | the **PMU** (masked) |
| `0x1FDC` | `0XFED5CFFF` | `0x2005cfff` | `0x1F80`, `0x1FA4`, `0x1FC8` | the **PMU** (masked) |
| `0x201C` | `0XFED5CFFF` | `0x2005cfff` | `0x1FE0` | the **PMU** (masked) |
| `0x2094` | `0XFED5CFFF` | `0x2005cfff` | `0x2020`, `0x2074` | the **PMU** (masked) |
| `0x2208` | `0XFED5CFFF` | `0x2005cfff` | `0x2114`, `0x21EC` | the **PMU** (masked) |
| `0x2324` | `0XFED5CFFF` | `0x2005cfff` | `0x220C`, `0x22B8` | the **PMU** (masked) |
| `0x2478` | `0XFEF0320C` | `0x0000320c` | `0x235C` | a word in the data block |
| `0x25B8` | `0XFEF0320C` | `0x0000320c` | `0x2480` | a word in the data block |

("loaded by" = the block offsets of the instructions that load the literal;
"physical" = the factory's own iomap translation. The machine-checked list is
produced by `analyze_sram_stub.py --patch`.)

### 3.2 Data block — the device base table

| file offset | in the SRAM | value | physical | what |
|---|---|---|---|---|
| `0x27EC` | `0x0031EC` | `0xFED3_4000` | `0x2003_4000` | PMU / clock block |
| `0x27F0` | `0x0031F0` | `0xFED8_0000` | `0x2008_0000` | — |
| `0x27F4` | `0x0031F4` | `0xFED8_4000` | `0x2008_4000` | — |
| `0x27F8` | `0x0031F8` | `0xFED8_8000` | `0x2008_8000` | — |
| `0x27FC` | `0x0031FC` | `0xFED3_C000` | `0x2003_C000` | **GPIO4** |
| `0x2800` | `0x003200` | `0xFED8_C000` | `0x2008_C000` | — |
| `0x2804` | `0x003204` | `0xFED3_E000` | `0x2003_E000` | **GPIO6** |

### 3.3 The one literal that is *not* an address

| pool | value | used as | result |
|---|---|---|---|
| `0x1890` | `0x1123_0000` | the delta `0x1013_0000 − 0xFEF0_0000` | added to `0xFEF0_31CC` |
| `0x1894` | `0xFEF0_31CC` | the virtual address of the boot reason | **`0xFEF0_31CC + 0x1123_0000 = 0x1013_31CC`** — physical |

**⇒ This pair works with the MMU off and must not be touched.** `VERIFIED`.

**⇒ Every other literal in §3.1 and §3.2 is a real (virtual) address and is
unmapped when the MMU is off.** `VERIFIED` — the factory's iomap is the only
thing that made them reachable, and we have no MMU.

---

## 4. The patch proposal

### 4.1 The general proof that the translation is exact

The factory's iomap is **affine with equal window sizes**: a window
`[v, v+size)` maps onto `[p, p+size)` with `p = (v − v_base) + p_base`. Hence for
**any** literal `L` inside a window and **any** offset `d` with
`0 ≤ L − v_base + d < size`:

```
(L − v_base) + p_base + d  ==  physical(L + d)
```

So replacing `L` by its physical equivalent preserves every `L + d` the code
forms — **including the negative offsets** used by the masked-pointer form,
because `0xFED0_4FFF` and `0x2000_4FFF` differ only in bits 31:28, and the
negative offsets only touch the low 28 bits. `VERIFIED`.

The two exceptions, both handled explicitly:

* the **addend pair** at `0x1890`/`0x1894` — never translated;
* the **data block's device table**, which is *data*, not code, and is read at
  run time by the code block — translated separately (§3.2).

### 4.2 The mandatory edit — four bytes

| file offset | old bytes | new bytes | old value | new value |
|---|---|---|---|---|
| **`0x0054`** | `ff 4f d0 fe` | **`ff 4f 00 20`** | `0xFED0_4FFF` | **`0x2000_4FFF`** |

**Why the surrounding arithmetic still holds** (`VERIFIED`):

| instruction | before | after the patch |
|---|---|---|
| `ldr r2, [r3, #-0xfef]` @ `0x14`/`0x18` | `0xFED0_4FFF − 0xFEF = 0xFED0_4010` | `0x2000_4FFF − 0xFEF = 0x2000_4010` — the CRU clock-gate **control** register |
| `str r2, [r3, #-0xfef]` @ `0x24` | `0xFED0_4010` | `0x2000_4010` — same register |
| `ldr r3, [r2, #-0xfe3]` @ `0x38` | `0xFED0_4FFF − 0xFE3 = 0xFED0_401C` | `0x2000_4FFF − 0xFE3 = 0x2000_401C` — the clock-gate **status** register |

No instruction changes; only the constant does. The low 28 bits of the literal
(`0x004FFF`) are unchanged, which is exactly what the negative offsets rely on.

**This is the only edit needed for the code that actually runs** — the reset
routine (already safe) and the entry function (this one literal). `VERIFIED`.

### 4.3 The complete patch — 74 four-byte edits

`analyze_sram_stub.py --patch` emits the whole list; the machine-checked result:

* **67** edits in the code block (every `0xFExxxxxx` literal **except** the
  addend at `0x1894`),
* **7** edits in the data block's device table (`0x27EC`..`0x2804`),
* **0** edits anywhere else — the rest of the blob is already MMU-off-safe.

Resulting hashes of the patched blob (for the provenance file):

| | sha256 |
|---|---|
| patched code block | `295bef5e7c81e945f8d04416fd65db5679b80778000942e84283895f114ded9d` |
| patched data block | `c2f625bbbe7a52938002b1283fcd8ec74809ea114432338102a2b76a6fb253b3` |
| patched whole binary | `ee5fba7b8d2f0189e9d289d5af3e46fbe8ec7bc0ab9c704f87e68346a07a5d40` |

**⚠ The provenance file must change with the blob.**
`firmware/kernel/data/factory_sram_stub.provenance.md` says "The two blocks are
copied verbatim, with **no** change of a single byte", and
`firmware/kernel/src/loader_reboot.rs` pins the two block hashes
(`SRAM_CODE_SHA256`, `SRAM_DATA_SHA256`) in a host test. A patched blob needs:
new hashes, a new provenance section saying exactly which 74 words were changed
and why, and the test's expected hashes updated. **This note does not make those
changes** (only the report and the analysis script were in scope).

**Why patch the whole block and not just the four bytes?** Because the block is
a library: *if* the post-`mov pc,#0` continuation reaches any of the other 24
functions — the DDR setup, the UART `putchar`, the PMU helpers — those would
fault on their own virtual literals. Patching the whole block makes the copy
**uniformly MMU-off-safe**, so the behaviour no longer depends on which
continuation the SoC chooses. The extra 70 edits are risk-free (each is a
provably exact translation) and they remove a whole class of failure.

### 4.4 The alternative — a flat identity MMU — and why it does not work

The briefing asks for the alternative if the patch is impossible. **The patch
*is* possible**, so the alternative is not needed — but for the record, and
because it is the obvious next question:

> *Set up a flat identity MMU mapping for these windows before the call.*

**It cannot work as stated.** `VERIFIED`:

1. **The stub turns the MMU off itself.** Block offset `0x1770` is
   `bic r3, r3, #1` (clear `SCTLR.M`), written back at `0x1788`, and the MMU is
   never re-enabled. Everything after that — including `mov pc, #0` — runs with
   **the MMU off**, no matter what our kernel did before the call. A mapping
   that exists before the call is **destroyed by the call**.
2. **To keep the MMU on, the stub's `bic r3, r3, #1` would have to be patched
   out** (4 more bytes, at file offset `0x176E`… the instruction at block offset
   `0x1770`), and then the factory's whole virtual map would have to be
   reproduced: 25 windows, page tables, `TTBR0`, `TLB` maintenance, and
   `CPACR` changes (our kernel's `CPACR = 0x00f00000` leaves the **PL1**
   instruction access to CP10/CP11 *disabled* — `CPACR[13:8] = 0` — so the
   `mcr p15, …, c8, …` operations would first have to be enabled).
3. **The page tables would have to live in DRAM** — and the stub's whole
   purpose is to survive the SoC reset, after which the DRAM contents are not
   guaranteed.

So the **literal translation is not merely the smaller change, it is the only
one that works.**

### 4.5 The `r0` / `r1` caveat — a second, independent defect

`VERIFIED` — the entry function's behaviour depends on the register state at
`mov pc, #0`:

* `r1` at that moment is the **boot reason** (`0x1888aaff`, or `0` if the reason
  was not read) — the routine does not touch `r1` after `0x1768`;
* `r0` is **whatever the caller had** — our kernel does `blx` to the routine
  and the compiler leaves `r0` undefined.

With `r1 ≠ 0` the helper **clears** clock-gate bit `r0` and polls the status
until the bit reads 0; with `r1 = 0` it **sets** the bit and polls until the bit
reads 1. Either way it **touches a real clock gate** and **polls** — and if the
gate's status never reaches the wanted value, the poll at `0x4C` loops **for
ever**, with no output: a silent hang, exactly the failure mode this whole
exercise exists to remove.

**Recommendation (not applied — `loader_reboot.rs` was out of scope):** our
kernel should set `r0` and `r1` deterministically before the `blx`, and should
pick values that make the helper's poll terminate. `r0 = 0`, `r1 = 0` makes it
*enable* gate 0 and wait for it — which terminates if gate 0 is a real gate.
`r1 = 1` (disable) with a gate that is already off also terminates immediately.
**What the factory itself passes is `UNKNOWN`** — the factory's `rk29_arch_reset`
calls the routine with `blx r3` at factory file `0x03A2A0`, and `r0`/`r1` at
that point are not determined by any artefact in hand.

---

## 5. The cache question

**The facts on this board** (`VERIFIED`, from the eighth image's own boot print
in `research/boot/live/our-kernel-boot8-20261111.txt`):

```
vbar=0x60408000 cpacr=0x00f00000 sctlr=0x00c50078 fpexc=0x40000000
```

* `SCTLR = 0x00c50078` ⇒ **M = 0** (no MMU) · **C = 0** (**D-cache off**) ·
  **I = 1** (**I-cache ON**) · bit 13 = 1.
* `CPACR = 0x00f00000` ⇒ `TRn = 0xF`: the *System register* interface has full
  access to CP10/CP11, so the stub's `mcr p15, …, c8, …` and `c7, …` are
  permitted (`INFERRED` from ARMv7's CPACR layout; the PL1 *instruction* access
  to CP10/CP11 is off, but the stub uses the System register form).
* `FPEXC = 0x40000000` ⇒ the **extended** exception frame is in use. The frame
  layout is unchanged for our purposes: word 14 is still the PC, word 15 the
  CPSR.

**⚠ The module's comment is wrong.** `firmware/kernel/src/loader_reboot.rs`
(`jump_to_sram_reset_routine`) says: *"This kernel runs with the caches **off**
(… `M = 0`, `C = 0`, `I = 0`)"*. **`I = 0` is false — the I-cache is ON.**
`VERIFIED` from `sctlr=0x00c50078` (bit 7 set).

### 5.1 The spec a correct implementation must follow

**The hazard.** The stub is **written through the SRAM's low alias**
(`0x0000_0000`..`0x0000_25FF`) and **executed through the high alias**
(`0x1013_0000`..`0x1013_25FF`). Even if the two aliases are the same physical
memory (which the factory's own success implies), the **I-cache is physically
tagged** and the **D-cache is physically tagged**, so:

* a **dirty D-cache line** written under the low alias's physical tag would have
  to be **cleaned** before the CPU fetches the code through the other alias;
* a **stale I-cache line** for the same physical address would be **used**
  instead of the freshly written bytes.

**A correct implementation must do, in this order:**

1. **Before the copy** — if `SCTLR.C` is set, **clean and invalidate the whole
   data cache** by set and way (`MCR p15, 0, Rt, c7, c14, 2` for every
   way/set). The factory does the equivalent here (`flush_cache_all()`, factory
   file `0x005980`). *On this board this step is a no-op: `C = 0`, so every store
   already reaches memory.* `VERIFIED`.
2. **Write the copy** — the 12 KiB zeroing, the 0x2600-byte code block at
   `0x0000_0000`, the 4 KiB zeroing and the 0x228-byte data block at
   `0x0000_3000`, plus the boot reason at `0x0000_31CC`. Because `C = 0`,
   these stores are already in memory when they complete. `VERIFIED`.
3. **After the copy, before the jump** —
   a. if `SCTLR.C` is set, **clean and invalidate the whole data cache** again
      (same set/way loop) and `dsb sy`;
   b. **invalidate the whole instruction cache**:
      `MCR p15, 0, <Rt>, c7, c5, 0` (ICIALLU), then `dsb sy; isb sy`.
      *This step is mandatory on this board, because `I = 1` and because the
      reset vector — physical `0x0000_0000` — is the address the CPU will fetch
      from after the SoC reset. A stale I-cache line there would execute stale
      code.* `VERIFIED` that `I = 1`; `INFERRED` that a stale line could exist.
4. **The stub's own SCTLR write does not help.** The stub clears
   `SCTLR` bits 0, 2, 11, 12, 13 and 28. On ARMv7-A the **I-cache enable is
   bit 7**, which the stub does **not** touch — so the stub leaves the I-cache
   **enabled** across the whole hand-over. `VERIFIED` (the bit masks, read out
   of the bytes) / `INFERRED` (the ARMv7 bit assignment).

**Concretely, the current module's `flush_data_cache()` is half the job.**
It handles step 1 and step 3a (correctly, and it correctly no-ops when `C = 0`)
but **there is no I-cache invalidation anywhere** in the tree. `VERIFIED` by
inspection of `firmware/kernel/src/loader_reboot.rs`.

### 5.2 Why the I-cache matters here even more than it looks

After the stub's soft reset, the CPU's reset vector is physical `0x0000_0000`
(`mov pc, #0`; and the factory's own block sits there). **That fetch is an
I-cache fetch.** If the I-cache holds a line for physical `0x0000_0000` from
*any* earlier execution — the ROM's, the loader's, or our own early boot, when
`VBAR` was still 0 and the vectors were at `0x0000_0000` — the CPU would
execute **stale bytes** instead of the factory's stub. That is a mechanism that
would produce exactly the kind of **wild, unexplained faulting pc** the 2026-11-11
failure shows (§6).

**⇒ The I-cache invalidate (step 3b) should be added to `jump_to_sram_reset_routine`
before the `blx`, together with a `dsb sy; isb sy`.** It is four instructions
and it removes a real, silent failure mode. (Not applied here — out of scope.)

---

## 6. Where `pc=0xc025c106` could come from

### 6.1 What the reconstruction predicts

| hypothesis | predicted faulting pc | predicted DFAR | predicted `insn=` line |
|---|---|---|---|
| **the virtual read faults** (the stub runs cleanly; the entry function reads `0xFED0_4010`/`0xFED0_401C`) | block offset `0x14`/`0x18`/`0x38` ⇒ physical **`0x0000_0014`/`0x0000_0018`/`0x0000_0038`** (low alias) or **`0x1013_0014`/`0x1013_0018`/`0x1013_0038`** (high alias) | **`0xFED0_4010`** or **`0xFED0_401C`** | **yes** — all of these are `< 0x1000_0000` |
| **the copy was stale** (the SRAM held other bytes) | wherever those bytes take the CPU: normally a word-aligned address in the SRAM (`0x1013_xxxx`) or in DRAM (`0x60xx_xxxx`); a misaligned target is possible only if a misdecoded branch produced one | whatever that garbage addresses | only if `< 0x1000_0000` |
| **the CPU was not executing our copy at all** (e.g. the reset vector is the mask ROM, or the I-cache served stale bytes) | arbitrary | arbitrary | maybe |

### 6.2 What the observation actually is

The eighth image's handler (`git show 91cc73c:firmware/kernel/src/main.rs`,
lines 285–305) printed:

```rust
let pc   = read_volatile(frame.add(14));
let cpsr = read_volatile(frame.add(15));
… " pc=0x" … write_hex(pc) … " cpsr=0x" … write_hex(cpsr) …
if pc < 0x1000_0000 { … " insn=0x" … }        // <-- the eighth image HAD this
```

The observed line was

```
EXCEPTION slot=4 pc=0xc025c106 cpsr=0x3500a300
EXCEPTION_HALT
```

**Two hard facts follow:**

1. **There is no `insn=` line** ⇒ `pc ≥ 0x1000_0000`. `VERIFIED`
   (the eighth image's handler is the one above; the `insn=` print predates the
   eighth image — it is in commit `91cc73c` of 2026-11-10 22:42, the tree the
   eighth image was built from at 03:00).
2. **`0xc025c106` is 2 mod 4** ⇒ it is **not a legal ARM instruction address**
   (the CPU was in ARM state — `cpsr` bit 5 (T) = 0). `VERIFIED`.

**⇒ The observed fault is NOT "the stub's virtual read faulting cleanly".**
Every address the stub could fault at is `< 0x1000_0000`, and the handler would
have printed the offending instruction. **Both predictions of the
"virtual-read-faults" hypothesis fail.**

**⇒ The observed pc is also not what a stale copy normally produces**: a stale
byte stream still executes *instructions*, and an instruction address is
word-aligned. A 2-mod-4 pc means either (a) the CPU branched to a misaligned
address and the core took it (Cortex-A8's behaviour for a misaligned fetch is
UNPREDICTABLE and it can keep the misaligned value in PC), or (b) **the frame
our handler read is not a faithful exception frame**.

**About the CPSR.** `0x3500_a300`:
`I = 0`, `F = 0` — **exactly what our module produces**, because it executes
`cpsid i` / `cpsid f` before the hand-over (`disable_interrupts()`); `T = 0`
(ARM); `V = 1`, `C = 1`, `Z = 0`, `N = 0`. The **mode field is `0b00000`**,
which is *not* Supervisor (`0b10011`) — our kernel runs in Supervisor mode.
`HYPOTHESIS`: the mode bits say the interrupted context was **User** mode, i.e.
the CPU inherited that mode from whatever ran before it (the Rockchip loader),
and our kernel never changed it. That is consistent with `I = 0`/`F = 0` and
with the frame being genuine. `UNKNOWN` — the loader's mode is not recorded in
any artefact in hand.

### 6.3 The answer

**The observed pc is not derivable from the stub's bytes.** It is not the
address of any instruction in the factory's block, it is not word-aligned, and
it is above the range where the handler would have printed the instruction.
The most consistent reading is:

> **the CPU was not executing the factory's bytes when it aborted.** Either the
> copy in the SRAM was not the factory's block (a stale copy), or the CPU was
> executing something else entirely at the reset vector (the mask ROM, or a
> **stale I-cache line** — §5.2), or the frame was not a faithful exception
> frame.

`INFERRED` — and, importantly, **not** the "the stub's virtual read faulted"
story that the earlier note assumed. That story is *right about the defect*
(the stub does use virtual addresses, and they are unmapped with the MMU off)
but **wrong about the failure's shape**: it predicts a faulting pc in the SRAM,
below `0x1000_0000`, with an `insn=` line.

### 6.4 The extra evidence that would separate the cases

1. **DFAR** — but **not as the ninth image currently prints it.**
   `data_fault_address()` returns `None` when `SCTLR & (1 << 13) == 0`, and
   **the stub clears bit 13 itself** at block offset `0x1774`
   (`bic r3, r3, #0x2000`). A fault *inside* the stub therefore prints **no
   `dfar=` line at all**, even on the ninth image. `VERIFIED`.
   **Fix: read DFAR unconditionally** (or gate it on the exception being a data
   abort, not on `SCTLR.V`). With DFAR in hand:
   * `dfar = 0xFED0_4010` or `0xFED0_401C` ⇒ the virtual read is the cause and
     the pc is an artefact;
   * `dfar` = anything else (a DRAM address, `0x1013_xxxx`, `0x0000_xxxx`) ⇒ the
     copy was stale or the CPU ran elsewhere.
2. **The "after the copy" measurement lines** — the module already prints the
   eight words at `0x0000_0000` and at `0x1013_0000` and **refuses** the
   hand-over if the high alias does not hold the factory's block. The 2026-11-11
   capture of those lines was **lost** (`/tmp/tb176/loader-handover.log` holds
   only the 32 bytes of the previous probe; the 45-second capture stopped
   before the hand-over). **Re-capture them.** `VERIFIED`.
3. **The instruction at the faulting pc** — widen the handler's `insn=` limit
   from `0x1000_0000` to `0xFFFF_FFFF` (guarded by a readable-range check), so a
   pc like `0xc025c106` is decoded too. `VERIFIED` that the eighth image
   skipped it.
4. **The frame itself** — print `sp` and the frame base, so one can tell a real
   exception frame from a stale one.
5. **The `r0`/`r1` at the jump** — print them before the `blx`; they decide
   what the entry function does (§4.5) and a wrong `r0` can turn the hand-over
   into a silent infinite poll.

---

## 7. What is still open

| # | question | status |
|---|---|---|
| 1 | **What executes at physical `0x0000_0000` after the reset** — the mask ROM's entry, or the CPU SRAM's content? | `UNKNOWN` — the repo already flags it (`LOADER-HANDOVER-FAILURE.md` §FQ1 and §6 UNKNOWN #1/#4). The patch removes the MMU dependency from the SRAM's content; it cannot make the mask ROM's entry MMU-off-safe. |
| 2 | **Does the SoC soft reset actually reset the ARM core?** The stub writes the release *after* the assert, so the CPU must keep running — `INFERRED`. If the core does reset, the CPU comes up at the reset vector with `VBAR = 0` and `SCTLR` at its reset value, and the vectors would be the SRAM's own bytes. | `UNKNOWN` |
| 3 | **Is `0x0000_31CC` the same word as `0x1013_31CC`?** The alias the whole design rests on. | `INFERRED` from the factory's 2026-11-08 live success; the ninth image's measurement would settle it. |
| 4 | **What `r0`/`r1` does the factory pass into the reset routine?** | `UNKNOWN` — not determined by any artefact in hand (§4.5). |
| 5 | **Is the mode field `0b00000` (User) in the observed CPSR inherited from the loader?** | `HYPOTHESIS` (§6.2). |
| 6 | **Does the factory's own execution of the block ever run with the MMU off?** If it does, the factory would fault on `0xFED0_4010` exactly as we do — so either the factory's continuation does not reach offset 0, or the factory's MMU is still on. | `UNKNOWN` — and it is the reason the factory's success and our failure are not the same event. |

---

## 8. Reproducing this

```sh
# the reconstruction, the literal table and the byte-exact patch
python3 tools/kernel-recover/analyze_sram_stub.py
python3 tools/kernel-recover/analyze_sram_stub.py --full
python3 tools/kernel-recover/analyze_sram_stub.py --patch

# the factory's own disassembly (needs /tmp/texet-work/{kernel_0.Image,System.map})
python3 tools/kernel-recover/disasm.py 0xc091d000 0x40
```

The script needs the `capstone` package (5.0.7 is installed) and, for the
iomap rows, the recovered factory kernel in `/tmp/texet-work/kernel_0.Image`;
without it, the iomap section degrades gracefully and the disassembly still
runs.
