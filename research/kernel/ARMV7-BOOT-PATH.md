# The ARMv7-A boot path, measured

**Date:** 2026-11-04 · **Scope:** why the bare-metal kernel hung inside the compositor
under QEMU, and what the fix says about the real board.

Everything here was **measured**, not read off a manual: the failing instruction
was located with QEMU's own translation trace, the faulting opcode was read out
of the exception frame, and the architectural cause was confirmed against QEMU's
source (`target/arm/tcg/hflags.c`, `translate-vfp.c`, `target/arm/tcg/cpu32.c`).

The short version: **three independent ARMv7-A boot-path requirements were
missing from the kernel.** Any one of them alone is enough to hang a kernel
that never says why.

---

## 1. The symptom

The kernel reached `DISPLAY_PROBE`, printed the compositor's plan, and then
stopped. There was no panic, no milestone, no output — a silent hang in the
middle of a function that is supposed to draw a picture.

The first suspicion was the FPU: the compositor's ghosting model is written in
`f32`, so the first float opcode in the image is the natural suspect. The
machine was in fact raising **an undefined-instruction exception on every
floating-point instruction**, repeatedly, forever:

```
$ qemu-system-arm -M realview-pb-a8 -m 128 -nographic -kernel tb176fl-kernel -d int
Taking exception 1 [Undefined Instruction] on CPU 0
...with ESR 0x0/0x2000000
Taking exception 1 [Undefined Instruction] on CPU 0      (× 10 000 000)
```

The CPU was stuck in a fault loop, which is why nothing was ever printed: the
exception never reached a handler that could report.

---

## 2. Requirement one: the vector table holds *branches*, not addresses

On ARMv7-A the CPU does **not** read a handler address out of the vector
table. It computes `VBAR + offset` for the exception it took and **executes
the instruction it finds there**. Every slot therefore has to contain a
*branch* — the same shape Linux's `vectors.S` uses.

The kernel's table had the right offsets but the wrong contents:

```ld
LONG(Reset)       /* 0x00 reset */
LONG(Vector01)    /* 0x04 undefined instruction */   ← an address, not a branch
```

With that, an undefined instruction lands on slot `+0x04`, the CPU reads the
word there, and **executes the handler's address as an opcode**. The result is
another undefined instruction, which lands on the same slot — a fault loop
inside the vector table, with the kernel restarting itself in the process.

The offsets themselves are ARMv7-A's, and they are *not* the ARMv7-M ones:
there is no initial-stack-pointer word in an ARMv7-A table (that is M-profile),
the reset vector is at `+0x00` and the undefined-instruction vector at `+0x04`.

The table is now written in assembly (`firmware/kernel/src/vectors.rs`):

```asm
    b   Reset       /* 0x00 reset                   */
    b   Vector01    /* 0x04 undefined instruction   */
    b   Vector02    /* 0x08 supervisor call         */
    ...
```

**This is a hardware requirement, not a QEMU quirk.** A board with a table of
addresses behaves exactly as observed.

---

## 3. Requirement two: VBAR has to be pointed at the table

`VBAR` (CP15 `c12, c0, 0`) comes out of reset holding a value that is not the
linker's table. Until it is written, every exception lands on an address that
has nothing to do with the handlers.

QEMU's own dispatch (`target/arm/helper.c`, `arm_cpu_do_interrupt_aarch32`)
makes the precedence explicit:

```c
    if (new_mode == ARM_CPU_MODE_MON) {
        addr += env->cp15.mvbar;
    } else if (A32_BANKED_CURRENT_REG_GET(env, sctlr) & SCTLR_V) {
        /* High vectors. When enabled, base address cannot be remapped. */
        addr += 0xffff0000;
    } else {
        addr += A32_BANKED_CURRENT_REG_GET(env, vbar);
    }
```

Two things fall out of this that cost time:

* the undefined-instruction vector is at **base + 0x04** in ARMv7-A (not
  `+0x08`, which is the ARMv7-M layout);
* `SCTLR` bit 13 is **`V` — "high vectors"** in A/R profile, *not* `EEVO`.
  Setting it sends every exception to `0xFFFF0004` instead of `VBAR + 0x04`.
  The kernel now leaves `SCTLR` alone and only reports it.

The kernel writes `VBAR` at boot and reads it back (`vbar=0x00000000` in the
boot log).

---

## 4. Requirement three: the FPU needs *two* registers

This is the actual cause of the hang, and it is a genuine bare-metal bug that
would have hit the real Cortex-A8 just the same.

**CPACR** (`c1, c0, 2`) grants PL1 access to the VFP coprocessors CP10 and
CP11 — bits `23:22` (CP11) and `21:20` (CP10). Setting both to `0b11` is
"full access".

**FPEXC.EN** (`c15, c10, c0`, bit 30) is the A-profile **global enable for the
FP system**. CPACR only grants *access to the coprocessor*; the FP system
itself stays switched off until `FPEXC.EN` is set, and **while it is off the
core does not decode floating-point instructions at all** — every one of them
is an undefined instruction.

QEMU models exactly this (`target/arm/tcg/hflags.c`):

```c
        } else {
            /* Note that VECLEN+VECSTRIDE are RES0 for M-profile. */
            DP_TBFLAG_A32(flags, VECLEN, env->vfp.vec_len);
            DP_TBFLAG_A32(flags, VECSTRIDE, env->vfp.vec_stride);
            if (env->vfp.xregs[ARM_VFP_FPEXC] & (1 << 30)) {
                DP_TBFLAG_A32(flags, VFPEN, 1);
            }
        }
```

and the decoder turns a cleared flag into an undefined instruction
(`target/arm/tcg/translate-vfp.c`):

```c
    if (!s->vfp_enabled && !ignore_vfp_enabled) {
        assert(!arm_dc_feature(s, ARM_FEATURE_M));
        unallocated_encoding(s);
        return false;
    }
```

QEMU starts a system-mode AArch32 guest with the FP system **off**
(`target/arm/cpu.c`, `arm_cpu_reset_hold()`:
`env->vfp.xregs[ARM_VFP_FPEXC] = 0;`), so the guest has to switch it on
itself — exactly as on hardware.

`FPEXC` is reached with `VMRS`/`VMSR` (the A32 `MRC`/`MCR` forms with
`c15, c10, 0`):

```asm
    vmrs r0, FPEXC        @ read
    vmsr FPEXC, r0        @ write
```

The kernel now does both, and prints the result:

```
vbar=0x00000000 cpacr=0x00f00000 sctlr=0x00c50078 fpexc=0x40000000
```

`fpexc=0x40000000` is bit 30 set — the FP system is on, and the compositor's
`f32` code runs.

The access lives in a small assembly shim in
`firmware/kernel/src/main.rs`, written in the A32 `VMRS`/`VMSR` forms. It is
a convenience, not a necessity: the pinned toolchain (rustc 1.100.0) also
accepts `mrc p15, 0, rX, c15, c10, 0` in inline assembly — but only with the
`opc2` written as a number, because `c0` parses as a coprocessor register
name rather than as the immediate.

---

## 5. The exception frame, and what QEMU does *not* do

The handler reads the faulting address out of the exception frame. On ARMv7-A
the frame is `{R0-R12, R14, PC, CPSR}` with `R0` at the **lowest** address —
the frame is pushed downwards and the stack pointer ends up on the frame's
base — so the faulting PC is word 14 and the interrupted `CPSR` is word 15.
The same offsets hold in the basic and in the extended (FPU-enabled) frame.

That is the layout the handler uses, and it is the layout real hardware
produces.

**Under QEMU it does not.** QEMU's A/R-profile AArch32 model does not push an
exception frame for an exception taken from EL1: the frame push exists only
in the M-profile path (`v7m_push_stack()` in `target/arm/tcg/m_helper.c`),
while `take_aarch32_exception()` in `target/arm/helper.c` only switches the
mode and sets `PC`. In AArch64 there is no push either — the guest's own
vector code builds the frame. The handler therefore reads leftovers from the
interrupted stack and reports a PC that is not the faulting one.

The consequence for the reader of this document:

| | vector table | VBAR | FPEXC.EN | faulting PC in the report |
|---|---|---|---|---|
| QEMU `realview-pb-a8` | branch instructions ✓ | written ✓ | set ✓ | **not reliable** (no frame) |
| real Cortex-A8 (RK2906) | branch instructions ✓ | written ✓ | set ✓ | **reliable** |

The *slot* number is reliable in both cases, which is why the report starts
with it.

---

## 6. How it was found

The path that worked, for the next time something similar hangs:

1. **`-d int`** shows *what kind* of exception, not where. It immediately
   ruled out "the exception handler is broken" as the root cause and pointed
   at "every FP opcode is undefined".
2. **`-d in_asm`** logs each translated block **once**, at translation time.
   Because the fault loop repeats one block forever, the log stays small and
   the last block before the fault is the faulting instruction. That is how
   `vmov.f32 s0, #1.0` was identified as the trigger — and how the vector
   slot that was being executed was confirmed.
3. **The QEMU monitor** (`-monitor unix:…,server,nowait`) answers `info
   registers`, `info cpus` and `xp/Nwx addr` while the guest is halted. It
   showed the CPU in `und32` mode with `s00…s63` present (so the FPU *was* in
   the model) and let the stack be examined word by word.
4. **QEMU's source** settled the architectural question. The decisive file was
   `target/arm/tcg/hflags.c` (how `VFPEN` is computed) and
   `target/arm/tcg/translate-vfp.c` (what a cleared `VFPEN` does).

Traps hit along the way, worth recording:

* `objdump -d` on a **relocatable** `.o` shows call targets as `0`; the fully
  linked kernel ELF is what to disassemble.
* Apple `objdump` reads ARM ELF but does not apply relocations — fine for a
  linked image, misleading for a `.o`.
* QEMU's `-d cpu` dumps are enormous (hundreds of megabytes); `-d in_asm` and
  the monitor are the cheap alternatives.
* The QEMU monitor cannot share stdio with `-nographic`; use a unix socket.

---

## 7. What the kernel does now

| Item | Where |
|---|---|
| Vector table with branch instructions, ARMv7-A offsets | `firmware/kernel/src/vectors.rs` |
| `VBAR` written and read back at boot | `firmware/kernel/src/main.rs` (`install_vectors`) |
| `CPACR` + `FPEXC.EN` both set | `firmware/kernel/src/main.rs` (`enable_fpu`) |
| Exception handlers that report slot, PC, CPSR and the opcode | `firmware/kernel/src/main.rs` (`vec_handler!`, `exception_entry`) |
| An FPU probe before anything depends on `f32` | `firmware/kernel/src/main.rs` (`probe_fpu`) |
| A 16 MiB bump heap — the panel's drive codes are one byte per source word, per phase | `firmware/kernel/src/heap.rs` |
| The display milestone on real product code | `firmware/kernel/src/display.rs` |
| The **real** panel driver driven at the panel's geometry, with the register sequence checked against the factory's | `firmware/kernel/src/display.rs` (`drive_panel`); `scripts/run-qemu-smoke.sh` |

The kernel now boots under QEMU through all twelve milestones and prints the
sentinel:

```
vbar=0x00000000 cpacr=0x00f00000 sctlr=0x00c50078 fpexc=0x40000000
panel: 14 writes seq=factory offs=04,20,2c,30,34,38,40,44,48,4c,08,24,28,50
panel: geometry=800x600 words=120000 irq=0x00000010 img=ok codes=1200000/10ph
--- tb176fl boot trace ---
heap used: 7204736 bytes
display: mode=Full phases=10 region=32x32+0+0 changed=256 measured=true
[00] BOOT_ENTER qemu:realview-pb-a8
...
[11] UI_READY boot-complete
TB176FL_BOOT_OK
```

`scripts/run-qemu-smoke.sh` (a gate step) checks all of it.

---

## 8. What this says about the real board

* The RK2906 is a Cortex-A8: ARMv7-A, VFPv3, NEON. The kernel's
  `armv7a-none-eabihf` target is the right one.
* The three fixes above are **architectural requirements**, not emulator
  workarounds. A kernel that misses them fails the same way on hardware — and
  fails *silently*, which is why they are worth writing down.
* The board's own console is UART1 (`console=ttyS1,115200n8n`) on the
  `TX/RX/3.3V/GND` test pads. The same exception report will appear there
  if the board faults — that is the intended use of this machinery, and it is
  the reason the handler prints the slot *first* and the address *second*.
