# AUDIT-004 — independent verification of the 2026-11-04 findings

**Date:** 2026-11-04 · **Scope:** the ten claims added on 2026-11-04
(`research/EVIDENCE-INDEX.md` E-134…E-143), the research write-up
`research/kernel/ARMV7-BOOT-PATH.md`, and §3b/§3c of
`research/eink/EBC-REFRESH-SEQUENCE.md` · **Result:** **PASS with 14
corrections**, all of which were applied before this document was written.

Auditor: a Verifier agent, independent of the producer. It changed no project
file; it read the factory kernel with the repository's own disassembler, read
QEMU's source, built and ran the kernel, and ran the test suites.

---

## 1. What was checked, and how

| Source | Used for |
|---|---|
| `/tmp/texet-work/kernel_0.Image` + `System.map` (the recovered factory kernel) | every quoted address and machine word |
| `tools/kernel-recover/disasm.py` | the instruction sequences |
| QEMU `v11.1.3` sources (`helper.c`, `hflags.c`, `translate-vfp.c`, `cpu.c`, `cpu.h`, `m_helper.c`) | the exception model, the FP-enable model, the frame push |
| the **linked** kernel image (`tb176fl-kernel`) | what the code actually assembles to, not what it says |
| `cargo test -p texet-platform-rk29` (34), `-p texet-firmware-drivers` (4+3) | the cited tests |
| `scripts/run-qemu-smoke.sh` (live boot) | the boot-log claims |
| `tools/kernel-recover/verify_rst_emulation.py` | the byte-for-byte expansion claim |

## 2. Verdicts

| Claim | Verdict |
|---|---|
| **A** E-134 — the vector table holds branches; ARMv7-A offsets | **CONFIRMED** |
| **B** E-135 — `VBAR` must be written; SCTLR bit 13 is `V`, not `EEVO` | **CONFIRMED** |
| **C** E-136 — the FPU needs `CPACR` **and** `FPEXC.EN` | **CONFIRMED** (the stated *reason* for the assembly shim was wrong — #3) |
| **D** E-137/E-138 — the frame layout; QEMU pushes no frame for A/R AArch32 | **CONFIRMED** (one parenthetical wrong — #5) |
| **E** E-139 — the start flag is **added**, not OR-ed | **PARTLY CONFIRMED** — the mechanism is right, one machine word and one generalisation are wrong (#2, #4) |
| **F** E-140 — the drive-code byte is packed D,B,A,C from the low bits up | **CONFIRMED** |
| **G** E-141 — the expanded table is a broadcast | **CONFIRMED** |
| **H** E-142 — one output byte per source word, per phase | **CONFIRMED** |
| **I** E-143 — the second array is built by the factory | **PARTLY CONFIRMED** — every cited instruction is right; one citation and the direction of the substitution are wrong (#10, #14) |

**No claim was refuted, and none of the discrepancies changes an engineering
conclusion.** The substance of E-134…E-143 stands.

## 3. Notable confirmations

* The **linked** kernel's vector table really is sixteen `b` instructions at
  the ARMv7-A offsets — `+0x00 b #0x40` (Reset), `+0x04 b #0x5c`
  (Vector01), … `+0x3C b #0x104` — with **no initial-SP word**. The git
  history confirms the previous table really did hold `LONG(handler)` values.
* The FPEXC shim assembles to exactly `vmrs r0, fpexc` /
  `vmsr fpexc, r0` (`0xEEF80A10` / `0xEEE80A10`).
* The two LUT tests assert the **factory's** values, not the old ones:
  `0x5F` and `0x38` — recomputed by hand from the instruction sequence, and
  the old packing would have given `0xD5` for the first case.
* `verify_rst_emulation.py` emulates the factory's own `rst_format_change`
  under Unicorn and reports **"PASS: the expansion matches the kernel's own
  code byte for byte"** (125 phases, both sides `sha256 847e72ad…`).
* QEMU's `take_aarch32_exception()` (`helper.c`) writes **no memory at all**:
  it switches the mode, saves the CPSR and sets `PC`. There is no frame push
  for A/R-profile AArch32 anywhere in QEMU.

## 4. Discrepancies, and what was done about them

All fourteen were fixed in the same commit as this document; the numbers are
the auditor's.

| # | Discrepancy | Fix |
|---|---|---|
| 1 | `firmware/kernel/linker/qemu.ld` still documented the **ARMv7-M** layout (SP word at 0x00, reset at 0x04) | header replaced with ARMv7-A's layout and a pointer to `src/vectors.rs` |
| 2 | the machine word quoted for `add r1, r1, #0xA0000000` was `0xE2812A00`; the real one is **`0xE281120A`** (`0xE2812A00` would decode as `mov r2, r1`) | corrected in the evidence index, §3b and `ebc.rs` |
| 3 | "Rust's inline assembly cannot write these registers" is **false** on the pinned toolchain — `rustc --emit=asm` accepts `mrc p15, 0, r0, c15, c10, 0` | reworded: the shim is a convenience, and only the `opc2` must be a number (`c0` parses as a coprocessor register name) |
| 4 | "an address with bit 29 **or** 31 set carries out of bit 31" — bit 29 alone does **not** carry (`0x20000000 + 0xA0000000 = 0xC0000000`); it loses the flag's bit 29. And "below `0x2000_0000`" is stricter than the real rule | restated: the address must have bits 29 and 31 clear; `0x4000_0000` is usable |
| 5 | "the frame push lives in the M-profile path **and in the AArch64 path**" — QEMU pushes no AArch64 frame either | restated: the push is M-profile only; in AArch64 the guest builds its own frame |
| 6 | the FP reset was cited to `target/arm/tcg/cpu32.c`; the line is in **`target/arm/cpu.c`** (`arm_cpu_reset_hold()`) | citation corrected |
| 7 | E-133 still called the second array "panel data … it has to come from the device's own storage", and E-141 repeated the contradiction | both corrected to the derived-mask reading of E-143 |
| 8 | the boot output quoted in the research doc was stale (`heap used: 13808 bytes`, `changed=0`) | replaced with the live output (`7204736 bytes`, `changed=256`) |
| 9 | "a 1 MiB bump heap" — the heap is 16 MiB; the milestone's message hard-coded "8M" | the document corrected and the message now names the kernel's own size |
| 10 | "`ebc_info + 0x174` (`ebc_dsp_buf_get` @`0xC05A802C`)" — that function never touches the field | citation moved to `0xC05A1EA8`, where the field is read |
| 11 | the expansion's doc comment said the intermediate is `(phases + 3) / 4` bytes; the factory reads one u32 per group of **16** phases | corrected |
| 12 | the expansion's buffer is `phases * 64` bytes while the factory always writes a whole 1024-byte group | reconciled in the comment: the bytes for the phases actually driven are identical |
| 13 | the quoted instruction sequence was abridged — the `and #0x1e` lane masks and the `and #3` code masks were missing, so a reader would produce fields wider than two bits | the listing completed with every instruction |
| 14 | E-143 said the substituted nibbles go "into the source word"; they go into the **lane array's** word, and only where the corresponding mode byte is zero | corrected |

## 5. What this audit did *not* check

* Nothing about the physical device — no claim here depends on one.
* The QEMU-side statements are about the **emulator's model**, not about
  real hardware. Where the two differ, the document says so: on a real
  ARMv7-A core the exception frame *is* pushed, so the handler's PC and CPSR
  are the true ones there.
* The waveform container's own contents (the CRC, the 70 records) were
  re-checked by the repository's own emulator script rather than by hand —
  the script's verdict is quoted in §3.
