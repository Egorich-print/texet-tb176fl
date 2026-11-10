# The loader hand-over, fixed: the factory's own stub, the factory's own gating, the factory's own reset routine

**Date:** 2026-11-10 · **Board:** teXet TB-176FL (Rockchip RK2906/RK2918-class, Cortex-A8) ·
**Subject:** the implementation of the fix diagnosed in
[`LOADER-HANDOVER-FAILURE.md`](LOADER-HANDOVER-FAILURE.md).

**Objects (static reads only — no hardware was touched, no USB command, no
UART write):** the factory kernel
`research/device/rkflashtool/kernel-from-device.bin`
(sha256 `8d4c01a8…74b5c`, 5 339 176 bytes, load base `0xC0408000`), and the
factory kernel's own disassembly (`tools/kernel-recover/disasm.py`, capstone
5.0.7, ARM).

---

## 0. The short answer

Our kernel jumped to physical `0x0000_0000` with nothing there. The
diagnosis established that address zero is the **always-on CPU SRAM's low
alias**, and that the **factory kernel fills that SRAM with its own reset
stub at every boot**. We did not.

So we now do what the factory does, in the factory's order:

1. **install the factory's stub** in the CPU SRAM — a `0x2600`-byte code
   block at physical `0x0000_0000` and a `0x228`-byte data block at
   physical `0x0000_3000`, copied **verbatim** from the factory kernel, with
   the data cache cleaned first, exactly as the factory does;
2. write the **boot reason** (physical `0x0000_31CC` ← `0x1888AAFF`) and the
   **boot mode** (physical `0x2000_80DC` ← `6`);
3. **measure** — read the reason back through both aliases and print the
   words at address zero and at the SRAM's high alias, **before** anything
   can hang;
4. do the factory's **clock gating** (28 register-write operations — one of
   them a 0x40-byte memset — and 3 polls, in the factory's order);
5. **enter the factory's SRAM-resident reset routine** at physical
   `0x1013_1760`, which does the cleanup, the soft reset, the timer-0
   hand-over and the final `mov pc, #0` — in the always-on domain, with the
   MMU off, exactly as the factory does it.

The Rust code no longer performs the soft reset itself: the factory's
routine does it, and it is the factory's *own* bytes that do it.

---

## 1. What changed, file by file

| file | what |
|---|---|
| `firmware/kernel/src/loader_reboot.rs` | the whole hand-over: the stub install, the measurement, the clock gating, the entry into the factory's routine. The `Bus` trait became **address-based** (`write32(address, …)`, `read32(address)`, `write_bytes(address, bytes)`) — the factory's sequence is a list of *physical addresses*, several of which lie outside the blocks the old `Block` enum described (the CRU's clock-gate block at `0x2000_4000`, the always-on words at `0x1012_1C0C`, the unknown block at `0x2008_4004`), and the old block model could not even express them without inventing blocks. |
| `firmware/kernel/data/factory_sram_stub.bin` | the factory's two blocks, byte for byte (10 280 bytes). Committed; embedded with `include_bytes!` — a core macro, **no dependency** and **no generator step**. |
| `firmware/kernel/data/factory_sram_stub.provenance.md` | where the bytes come from, the offsets, the hashes, how to re-derive the binary, and the licence note. |
| `firmware/kernel/tests/loader_reboot.rs` | the host tests (see §7). |

**Nothing else was touched.** No flash was written; no USB command and no
UART write was issued.

---

## 2. The stub: where the bytes come from

| part | factory file offset | factory vaddr | length | sha256 |
|---|---|---|---|---|
| the **code block** | `0x515000` | `0xC091D000` | `0x2600` | `c0561b6f45eed5855a20fa68d958189c933685cb3faf35605bd0f52215e8f4b0` |
| the **data block** | `0x517600` | `0xC091F600` | `0x228` | `ebee32b079fb02c2fe6c20b78a0a6dd0730200309c5dcd3c273355e83fefccb0` |
| the **whole binary** (`factory_sram_stub.bin`) | — | — | 10 280 | `6c22e503d8e2391debb68ab9c728a86ce65ef6eb0b887ac95886c973d0d3b4ef` |

Both ranges were read out of the factory kernel and **verified before
anything was embedded**:

* the code block starts with `cmp r1, #0` (`0xE3510000`) — the factory's
  clock-gate helper, the block's first function;
* the **reset routine** is at **block offset `0x1760`** (factory file
  `0x516760`) — it starts with `ldr r3, [pc, #0x128]` (`0xE59F3128`) and ends
  with `mov pc, #0` (`0xE3A0F000`) at block offset `0x1888`;
* its literal pool holds `0x11230000` and `0xFEF031CC` — the factory's way
  of naming the **high alias** `0x1013_31CC` of the boot-reason word.

**Where the bytes go** (the factory's `rk29_sram_init`, factory file
`0x005950`–`0x005A14`, with its virtual addresses translated through its own
iomap row — virtual `0xFEF00000` at **PFN 0**):

| part | destination (physical) |
|---|---|
| the code block | `0x0000_0000` |
| the data block | `0x0000_3000` |

**Where we enter the factory's routine:** physical `0x1013_1760` — the
factory's own call site (`ldr r3, [pc, #0x44]`, literal pool `0x03A2E8` =
`0x10131760`, then `blx r3` @ `0x03A2A0`).

---

## 3. The hand-over, step by step

Every write is physical, and every one carries the factory file offset its
value was read from. "the factory" means the factory kernel's own
`rk29_arch_reset` (factory file `0x039F80`–`0x03A2A0`) and
`rk29_sram_init` (`0x005950`–`0x005A14`).

### Phase 0 — the stub (the factory's `rk29_sram_init`)

| # | what | physical address | value | evidence |
|---|---|---|---|---|
| 0.0 | the **cache clean** — the factory's own `flush_cache_all()`, **before** the copy | — | — | factory file `0x005978`–`0x005980`: the call into the BSS hook table's entry `[0]`, which sits exactly where the public `arch/arm/mach-rk29/sram.c` has `flush_cache_all()` (`E-267`). This module does the same maintenance itself, with `flush_data_cache()` |
| 0.1 | zero 12 KiB at the SRAM base | `0x0000_0000` .. `0x0000_2FFF` | `0` | factory file `0x005998` (`memset(0xFEF00000, 0, 0x3000)`) |
| 0.2 | the **code block** | `0x0000_0000` .. `0x0000_25FF` | the factory's bytes | factory file `0x0059B8` (`memcpy(0xFEF00000, 0xC091D000, 0x2600)`) |
| 0.3 | zero 4 KiB at the data window | `0x0000_3000` .. `0x0000_3FFF` | `0` | factory file `0x0059A8` (`memset(0xFEF03000, 0, 0x1000)`) |
| 0.4 | the **data block** | `0x0000_3000` .. `0x0000_3227` | the factory's bytes | factory file `0x0059F4` (`memcpy(0xFEF03000, 0xC091F600, 0x228)`) |

### Phase 1 — the hand-over

| # | what | physical address | value | evidence |
|---|---|---|---|---|
| 1.1 | the boot reason (first write — so that the measurement can read it back) | `0x0000_31CC` | `0x1888AAFF` | factory file `0x039FE0` (`str r1, [r2]`, `r2 = 0xFEF031CC`) |
| 1.2 | **the measurement** (four reads, four lines on the console) | `0x1013_31CC`, `0x0000_31CC`, `0x0000_0000`+0..0x20, `0x1013_0000`+0..0x20 | — | the factory reads the reason at `0x101331CC` (factory file `0x516768`) |
| 1.3 | the boot reason **again** — the data block's copy of the word at `0x31CC` overwrites it, exactly as in the factory, where the reason is written *after* `rk29_sram_init` | `0x0000_31CC` | `0x1888AAFF` | factory file `0x039FE0` |
| 1.4 | the boot mode — "boot from USB" | `0x2000_80DC` (GRF+0xDC) | `6` | factory file `0x03A020` (`str r3, [r2, #-0xf23]`, `r2 = 0xFED08FFF`) |
| 1.5 | the **measurement** again — now it shows whether the copy landed | as 1.2 | — | — |
| 1.6 | the interrupts off | — | `cpsid i` ; `cpsid f` | factory file `0x03A024` / `0x03A028` |
| 1.7 | the clock gating — 28 register-write operations (27 single words + the 0x40-byte memset) and 3 polls, the factory's order (below) | — | — | factory file `0x03A030`–`0x03A284` |
| 1.8 | **enter the factory's SRAM-resident reset routine** | `0x1013_1760` | — | factory file `0x03A29C` (`ldr r3, [pc, #0x44]`) + `0x03A2A0` (`blx r3`) |

### Phase 1.7 — the clock gating, in the factory's order

| # | physical address | operation | evidence |
|---|---|---|---|
| 1 | `0x2000_0010` | `&= ~0x00000003` | factory file `0x03A034` (`bic r2, r2, #3`) |
| 2 | `0x2000_8058` | `&= ~0x000000C0` | factory file `0x03A064` (`bic ip, ip, #0xc0`) |
| 3 | `0x2008_4004` | `&= ~0x00000008` | factory file `0x03A070` (`bic r2, r2, #8`) |
| 4 | `0x2005_0000` .. `0x2005_003F` | zeroed (`0x40` bytes) | factory file `0x03A078` (`memset(0xFED50000, 0, 0x40)`) |
| 5 | `0x2000_0010` | `&= ~0x0000000C` | factory file `0x03A084` (`bic r2, r2, #0xc`) |
| 6 | `0x2000_0010` | `&= ~0x00000030` | factory file `0x03A0A8` (`bic r2, r2, #0x30`) |
| 7 | `0x2000_005C` | `← 0` | factory file `0x03A0C8` |
| 8 | `0x2000_0060` | `← 0` | factory file `0x03A0D0` |
| 9 | `0x2000_0064` | `← 0` | factory file `0x03A0D8` |
| 10 | `0x2000_0068` | `← 0` | factory file `0x03A0E0` |
| 11 | `0x2000_006C` | `← 0` | factory file `0x03A0FC` |
| 12 | `0x2000_0070` | `← 0` | factory file `0x03A104` |
| 13 | `0x2000_0074` | `← 0` | factory file `0x03A10C` |
| 14 | `0x2000_0068` | `← 0x00012802` | factory file `0x03A12C` (literal pool `0x03A2D8`) |
| 15 | `0x2000_4010` | `&= ~0x00000010` | factory file `0x03A14C` (`bic r2, r2, #0x10`) |
| 16 | `0x2000_401C` | poll until bit 4 reads `0` | factory file `0x03A15C` (`tst r2, #0x10`) |
| 17 | `0x2000_4010` | `&= ~0x00000020` | factory file `0x03A17C` |
| 18 | `0x2000_401C` | poll until bit 5 reads `0` | factory file `0x03A18C` (`tst r2, #0x20`) |
| 19 | `0x2000_4010` | `&= ~0x00000040` | factory file `0x03A1AC` |
| 20 | `0x2000_401C` | poll until bit 6 reads `0` | factory file `0x03A1BC` (`tst r2, #0x40`) |
| 21 | `0x2000_0068` | `← 0` | factory file `0x03A1D8` |
| 22 | `0x2000_002C` | `← (old & ~0x000001FF) \| 0x0000001C` | factory file `0x03A204` |
| 23 | `0x2000_0030` | `← (old & ~0x00FC0003) \| 0x005C0000` | factory file `0x03A21C` |
| 24 | `0x2000_0034` | `← (old & ~0x003FC007) \| 0x00200000` | factory file `0x03A234` |
| 25 | `0x2000_80C0` | `&= ~0x00200000` | factory file `0x03A244` |
| 26 | `0x2000_80BC` | `&= ~0x00000200` | factory file `0x03A250` |
| 27 | `0x1500_0000` | `← 0` | factory file `0x03A260` |
| 28 | `0x1010_0000` | `← 0` | factory file `0x03A268` |
| 29 | `0x1012_1C0C` | `← 0` | factory file `0x03A274` |
| 30 | `0x1012_1C18` | `← 0` | factory file `0x03A278` |
| 31 | `0x1012_1C1C` | `← 0x00000200` | factory file `0x03A280` |

Between the steps the factory executes `dsb sy` and a delay — `13`
iterations (`mov r3, #0xd`) after most of them, and `0x1D4C0` = 120 000
iterations (`movw r3, #0x1d4c0`) after each of the three polls. This module
does the same.

### Phase 2 — inside the factory's SRAM-resident reset routine (factory bytes, not our code)

| # | what | physical address | value | evidence |
|---|---|---|---|---|
| 2.1 | read the boot reason back | `0x1013_31CC` | — | factory file `0x516768` (`ldr r1, [r2, r3]`, `r2 = 0xFEF031CC`, `r3 = 0x11230000`) |
| 2.2 | the MMU, the vector base, the I-cache, the D-cache, the branch prediction and the TEX remap **off**; the TLB and the branch-target cache invalidated | — | — | factory file `0x51676C`–`0x51679C` |
| 2.3 | `CRU+0x74` ← `0x00019A00`, `dsb`, 130 spins | `0x2000_0074` | `0x00019A00` | factory file `0x5167C0` |
| 2.4 | `CRU+0x74` ← `0xFFFFFFFF`, `CRU+0x70` ← `0xFFFFFFFF`, `CRU+0x6C` ← `0xD9FDFDC0`, `dsb`, 1300 spins | `0x2000_0074` / `0x2000_0070` / `0x2000_006C` | `0xFFFFFFFF` / `0xFFFFFFFF` / `0xD9FDFDC0` | factory file `0x5167E8`–`0x516800` |
| 2.5 | the release: `CRU+0x6C` ← `0`, `CRU+0x70` ← `0`, `CRU+0x74` ← `0x00019A00`, `dsb`, 130 spins; then `CRU+0x74` ← `0`, `dsb`, 130 spins | — | — | factory file `0x516810`–`0x51684C` |
| 2.6 | the reason across the reset, in timer 0 | `0x2003_8008` ← `0`, `0x2003_8000` ← the reason | — | factory file `0x516858` / `0x51685C` |
| 2.7 | `dsb sy` ; `isb sy` ; `mov pc, #0` | — | — | factory file `0x516880`–`0x516888` |

**The Rust module writes none of phase 2.** It is the factory's own bytes,
and the host test pins them by their SHA-256.

### Three corrections to the diagnosis note

The note's tables were read by hand; re-reading the bytes gave three
differences, all of which the implementation follows:

1. **The note's §6 and §Q3 both omit three writes**: `CRU+0x6C` ← `0`,
   `CRU+0x70` ← `0` and `CRU+0x74` ← `0` (factory files `0x03A0FC`,
   `0x03A104`, `0x03A10C`). They are in the factory's sequence, between
   `CRU+0x68` ← `0` and `CRU+0x68` ← `0x00012802`.
2. **The note's §6 step 11 merges two writes.** The factory clears
   `CRU+0x10`'s bits 0 and 1 first (`bic r2, r2, #3`, factory file
   `0x03A034`) and its bits 2 and 3 later (`bic r2, r2, #0xc`, `0x03A084`).
   The note lists only the second.
3. **The note's step 9 address is wrong by `0x2000`.** The factory loads
   `r3 = 0xFED84FFF` (literal pool `0x03A2D0`) and reads
   `[r3, #-0xffb]` — that is virtual `0xFED84004`, which the factory's own
   iomap row (virtual `0xFED84000` → physical `0x20084000`) puts at
   physical **`0x2008_4004`**, not `0x2008_3004`.

---

## 4. What the console will print, in order

On the next attempt (console trigger `reboot loader`, or the power key):

```text
loader-reboot: entering the Rockchip loader (USB boot) ...
loader-reboot: sram [before the copy]: 0x101331cc = 0x1888aaff (the high alias)
loader-reboot: sram [before the copy]: 0x000031cc = 0x1888aaff (the low alias)
loader-reboot: sram [before the copy]: 0x00000000 = 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000
loader-reboot: sram [before the copy]: 0x10130000 = 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000
loader-reboot: sram: the factory's stub installed: 0x2600 bytes -> 0x00000000, 0x228 bytes -> 0x00003000
loader-reboot: sram [after the copy]: 0x101331cc = 0x1888aaff (the high alias)
loader-reboot: sram [after the copy]: 0x000031cc = 0x1888aaff (the low alias)
loader-reboot: sram [after the copy]: 0x00000000 = e3510000 13a0c001 03a0c001 159f3040 059f303c 15132fef 05132fef 11c2201c
loader-reboot: sram [after the copy]: 0x10130000 = e3510000 13a0c001 03a0c001 159f3040 059f303c 15132fef 05132fef 11c2201c
loader-reboot: sram: entering the factory's reset routine at 0x10131760
```

and then the board disappears — into the loader, if the loader comes up.

(The example assumes the loader left the SRAM **empty**. If the factory's
own block was still resident from an earlier boot, the two "before the
copy" lines would show `e3510000 …` instead of zeros — which is the
difference the note's UNKNOWN #1 is about.)

**How to read it.**

* the two `0x…331cc` lines: the reason written through the **low** alias
  and read back through the **high** one. **Two equal values** prove that
  the two aliases are the same word — that is the note's `INFERRED` claim,
  now measured. If the high alias does not come back with `0x1888aaff`, the
  low alias and the words at zero are **not read at all** (a read of an
  address that is not mapped can hang the board) and the lines say so.
* the `0x00000000` and `0x10130000` lines: the **eight words** at the two
  aliases of address zero. Before the copy they show what the loader left
  in the SRAM (zeros = empty; `e3510000 …` = the factory's block is still
  resident from an earlier boot). After the copy they show the factory's
  block — and, at `0x10130000`, they are **the jump target**: the hand-over
  is refused if they are not the factory's own eight words.
* the refusal, if it happens, is loud and leaves the board **alive**:

  ```text
  loader-reboot: REFUSING the hand-over: 0x10130000 does not hold the factory's block
  loader-reboot: the copy did not land, or the two aliases are not the same memory
  ```

  The board stays in this kernel; the owner's power cycle recovers it. The
  refusal exists because jumping into unverified bytes is the failure this
  fix is about — a hang with no output at all.

---

## 5. What could break, and what was decided

* **The clock gating** turns clocks off. One risk: the **console** could
  stop talking — which is why every diagnostic is printed *before* the
  gating. The **CPU-SRAM clock is not one of the gated ones**: there is
  **no** CPU-SRAM clock gate in the CRU at all (`VERIFIED`, `E-267`), so
  nothing in the gating can take the SRAM's clock away, and the correct
  value for "enable the SRAM's clock" is **nothing to write**. The factory
  says the same by its order — it copies into the SRAM *before* it configures
  a single clock (`rk29_sram_init` at factory file `0x6410`, before
  `rk29_clock_init2` at `0x6420`).
* **The two hook-table calls** (`0x03A290`, `0x03A298`) are **not**
  implemented: the table at `0xC0920328` is in BSS, so its entries cannot be
  read and cannot be called. It is the factory's **cache/MMU-maintenance**
  hook table — its 34 call sites are `paging_init`, `early_trap_init`,
  `arm_syscall`, `__flush_dcache_page`, `__flush_anon_page`,
  `dma_cache_maint`, … — so those two calls are cache maintenance, **not**
  clock enabling, and this module does the equivalent maintenance itself
  (`flush_data_cache()`). The same table's entry `[0]` is the factory's
  `flush_cache_all()`, called before the copy (`rk29_sram_init`, factory file
  `0x005980`) — this module cleans the data cache **before** the copy too.
* **The caches.** The stub is written through the SRAM's **low** alias and
  executed through its **high** one. This kernel runs with the caches
  **off** (it never writes SCTLR, so the reset value stands: `M = 0`,
  `C = 0`, `I = 0`) and every store therefore goes straight to memory — but
  the loader may have left caches on before it jumped to us, so the module
  reads SCTLR and **cleans the whole data cache** if the D-cache is on.
  It cleans it **before** the copy, where the factory does
  (`flush_cache_all()`, factory file `0x005980`), and once more right
  before the jump — the factory needs no second clean, because at its own
  boot the caches were still off (`INFERRED`).
* **The reason not coming back** does **not** refuse the hand-over. It
  degrades it: the loader then comes up in its normal flash-boot path
  instead of RockUsb, which is a *recovery* and not a hang. Refusing there
  would take away the owner's only route into the loader for no gain. The
  note's §6 recommends refusing; this implementation does not, and says so.

---

## 6. What remains UNKNOWN

Two of the questions that used to stand here are now **answered** — see §6.1.
The rest are still open:

| # | question | why it is open | what the next attempt will say |
|---|---|---|---|
| 1 | what executes at physical `0x0000_0000` after a reset — the mask ROM's entry, or the CPU SRAM's content? | the mask ROM is not in any artefact we hold | the `0x00000000` and `0x10130000` lines show the SRAM's content before and after the copy. They cannot say what the *ROM* would do — only that address zero is **writable RAM that we control** (the factory writes there too) |
| 2 | is `0x0000_31CC` really the same word as `0x1013_31CC`? | deduced from the 2026-11-08 live success, not measured | **measured now**: the two lines print both values |
| 3 | what does the ROM do with `GRF+0xDC`, and what does `6` mean to it? | only the mask ROM can answer | unchanged; the loader's banner is the answer ("Start RockUsb..." vs. the flash loader's) |
| 4 | does the ARM core's soft reset fetch its vector from `0x0000_0000`? | the factory reaches address zero with an explicit `mov pc,#0` | the factory's own bytes do the same thing we now do, and they work on this board |
| 5 | is the mask ROM mapped at `0x0000_0000` during a reset, and is the SRAM's alias coherent for the *cache*? | the factory's own behaviour is the only evidence | the copy's read-back at `0x10130000` is the practical check: if the two aliases are the same memory **and** the block is there, the jump target is right |

### 6.1 Resolved on 2026-11-10 — the SRAM's clock gate and the "runtime table"

Both questions are answered by `E-267`:

| question | answer | evidence |
|---|---|---|
| does the CPU-SRAM clock need enabling before the copy? | **no** — there is **no** CPU-SRAM clock gate at all, so the correct value is **"nothing to write"** | the CRU's four gate registers (`CLKGATE0..3` at `CRU+0x5C`, `+0x60`, `+0x64`, `+0x68`) encode **118 gates** (ids `0x00`–`0x75`), and the factory's clock-init table names **every one** of them — **none** is a CPU-SRAM / always-on-SRAM clock; the factory copies into the SRAM *before it configures a single clock* (`rk29_sram_init` at factory file `0x6410`, before `rk29_clock_init2` at `0x6420` and `ddr_init` at `0x6430`), so a clock-gated SRAM could not survive that order; `rk29_sram_init` itself contains **no CRU and no PMU access**; the three decrypted loader blobs never open, close or even read a gate |
| what is entry `[0]` of the table at `0xC0920328`? | the factory's **`flush_cache_all()`** — the table is a **cache/MMU-maintenance hook table**, **not** a clock table | its 34 call sites are `paging_init`, `early_trap_init`, `arm_syscall`, `__flush_dcache_page`, `__flush_anon_page`, `dma_cache_maint`, `__dma_alloc`, `flush_all_zero_pkmaps`, `unmap_area_sections`, `__arm_ioremap_pfn`, …; the call sits exactly where the public `arch/arm/mach-rk29/sram.c` has `flush_cache_all()`. This module does the same maintenance itself, with `flush_data_cache()` — **before** the copy, in the factory's order |

**What changed in the implementation:** the data cache is now cleaned
**before** the stub is copied (the factory's `flush_cache_all()` at factory
file `0x005978`–`0x005980`); the clean before the jump stays, because the
copy is written through one alias of the SRAM and fetched through the other.
**No register write was added, removed or changed** — the 28 gating writes
and the 3 polls are the factory's, byte for byte.

---

## 7. The tests

`firmware/kernel/tests/loader_reboot.rs` — **host** tests, run by
`cargo test --lib` (87 tests in the kernel's library in total, all green).

New or changed:

| test | what it pins |
|---|---|
| `the_stub_bytes_are_the_factory_s_own` | the SHA-256 of both blocks — computed by a small SHA-256 **in the test file**, so that the bytes are pinned by the hash the provenance file records, with no dependency |
| `the_stub_is_the_factory_s_own_reset_routine` | the block's first instruction, the reset routine at offset `0x1760`, its `mov pc, #0`, and its literal pool (`0x11230000`, `0xFEF031CC`) |
| `the_entry_address_is_the_factory_s_own` | `0x1013_1760` = the SRAM's high alias + `0x1760` |
| `the_stub_lands_where_the_factory_puts_it` | the exact bytes, the exact destinations (`0x0000_0000`, `0x0000_3000`) and the exact lengths (`0x2600`, `0x228`) |
| `the_stub_is_installed_before_the_reason_is_written_the_second_time` | the order: the reason, the stub, the reason again |
| `the_stub_install_writes_no_clock_gate` | the install writes **nothing outside the SRAM** — there is no CPU-SRAM clock gate to open, so the correct value is "nothing to write" (`E-267`) |
| `the_sram_is_cleared_before_the_blocks_are_copied` | the factory's two memsets |
| `the_gating_sequence_is_the_factory_s_own` | the 28 clock-gating writes, in order, with the values they leave behind (the memory is seeded with all ones, so every read-modify-write shows its mask) |
| `every_gating_step_carries_its_evidence` | every step of the table carries a label and a factory file offset |
| `the_boot_reason_and_the_boot_mode_come_before_the_gating` | the order of the three |
| `the_soft_reset_is_left_to_the_factory_s_own_routine` | the module never asserts the soft reset and never touches timer 0 |
| `the_measurement_reads_the_high_alias_first` | the read order |
| `the_measurement_skips_the_low_reads_when_the_high_alias_is_not_sane` | the hang-safety rule |
| `the_measurement_reads_both_aliases_and_the_words_at_zero` | what is measured |
| `the_measurement_is_printed_on_the_console` / `the_measurement_says_when_the_low_reads_were_skipped` | what is printed |
| `the_hand_over_goes_ahead_when_the_jump_target_holds_the_factory_s_block` | the happy path |
| `the_hand_over_is_refused_when_the_two_aliases_are_not_the_same_memory` | the refusal — the fake bus models the two aliases as separate memory |
| `a_clock_gate_poll_that_never_ends_does_not_hang_the_board` | the bounded poll |

The fake bus is the [`Bus`] seam: it is plain memory, it records every
access, and it models the CPU SRAM's two aliases (as the same memory, or as
two — the test asks for both answers). No MMIO happens on the host.

---

## 8. Licence

The factory kernel is GPL and this repository's firmware is GPLv3
(`docs/LICENSE-DECISION.md`, ADR-0013), so copying its bytes into the
firmware is licence-compatible. The attribution — the source file, the
offsets, the hashes, and the command that re-derives the binary — is in
`firmware/kernel/data/factory_sram_stub.provenance.md`.

`docs/THIRD-PARTY-LICENSES.md` records the copy as the **first** copy of
GPL code into this tree (amended 2026-11-10, `E-262`): the domain crates,
the host tools and the desktop companion are untouched and stay
`Apache-2.0 OR MIT`.

---

## 9. Reproducing the evidence

```sh
# the factory's hand-over writes (rk29_arch_reset)
python3 tools/kernel-recover/disasm.py C0441F80 0x320

# the factory's stub install (rk29_sram_init)
python3 tools/kernel-recover/disasm.py C040D950 0x180

# the factory's SRAM-resident reset routine
python3 tools/kernel-recover/disasm.py C091E760 0x140

# the factory's iomap rows (virtual -> physical)
python3 - <<'PY'
import struct
blob = open('research/device/rkflashtool/kernel-from-device.bin','rb').read()
for i in range(24):
    v, p, s, idx = struct.unpack_from('<IIII', blob, 0x01E908 + 16*i)
    print(f"vaddr=0x{v:08x} phys=0x{p<<12:08x} size=0x{s:08x}")
PY

# the stub's hashes
shasum -a 256 firmware/kernel/data/factory_sram_stub.bin
```
