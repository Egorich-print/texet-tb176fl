# The exception frame: what the board's own capture says about it

**Date:** 2026-11-12 · **Evidence:** `E-333` · **Status:** `VERIFIED` where marked

## Why this note exists

`E-331` left two things open about the 2026-11-11 board session: **where** the
book faulted, and whether the exception line it printed could be trusted at
all. The capture that produced that line — `/tmp/tb176/boot-console-10b.log`,
9 714 413 B, 65 613 chunks — was never read as **lines** (the project's rule:
`scripts/capture_lines.py` first, `E-314`). Read as lines, it answers both
questions, and it opens a third one.

## The capture, read as lines

`scripts/capture_lines.py` rebuilds **27 934** console lines from the 65 613
chunks. The first line is 26.254 s into the boot — the capture began late
(`E-317`), so the handover line is not in it. From there:

| moment | what the board said |
|---|---|
| 26.254 s | `panel: drive start` |
| 31.758 s | `vcom-probe: FAILED: the rail did not come up: Bus(Timeout)` — then the probe's own diagnostics: `vcom: pads sda=1 scl=1`, `pads0 sda=0 scl=0`, `gpio6 dr=0x02020000 dd=0x02020000`, `grf g1l=0x00005000 pull=0x000000e0`, `ext g1=0xfe7f205f (was 0xfe7f20df) pull was 0x00000020`, `en=0x61 b6run d=divider`, `st=0x01 b0busy b1nack`, `ev=0x00 b0tx b1rx b7err`, `cmd=0x00 5addr 4data 6stop`, `ctrl=0x0c b2on b3dir b4stop` |
| 32.126 s | `vcom-probe: rail down`; `panel: hw=mmio mode=0 chunks=0 bytes=0 nz=0 crc=0x00000000 frame=NO-DONE refresh=unmeasured error=the VCOM rail failed: Bus(Timeout) waveform=container`; `panel: geometry=600x800 …`; `panel: moved=0/480000`; `panel: residue: the experiment is over — the glass keeps the nothing stage` |
| 32.126 s | `--- tb176fl boot trace ---`, `heap used: 5018925 bytes`, `reader: books=1 bytes=2574 pages=3 page=0 toc=4 hits=3 ink=71225`, `display: mode=Full phases=54 region=600x800+0+0 changed=71225 measured=true` |
| 32.179 s | the **twelve milestones**, in order: `[00] BOOT_ENTER board:tb176fl-rk2906` … `[11] UI_READY boot-complete` |
| 32.198 s | **`TB176FL_BOOT_OK`** |
| 32.198 s | `loader-reboot: entering the Rockchip loader (USB boot) ...`; the SRAM's two aliases read before the copy; `loader-reboot: sram: the factory's stub installed: 0x2600 bytes -> 0x00000000, 0x228 bytes -> 0x00003000`; the same two aliases read **after** the copy (the bytes changed); `loader-reboot: sram: entering the factory's reset routine at 0x10131760` |
| 33.440 s | the first data abort — and then **27 888** of them |

**⇒ the board did not fail to boot. It booted.** The kernel reached
`TB176FL_BOOT_OK` on the real device, with all twelve milestones, and then
handed the SoC over to the Rockchip loader. The **VCOM probe** failed (the
chip did not answer on the bus) — the same verdict the eighth image gave
(`E-291`) — and the **hand-over** is where the session ended.

## The storm: 27 888 exceptions and not one verdict

Every one of the 27 888 lines is `EXCEPTION slot=4` — a **data abort**. And
**not one** of them is followed by the handler's `dfar=` line or by
`EXCEPTION_HALT`. The handler printed its first line and **never finished**:
it re-entered itself, and the board spent the rest of the capture (to
239.887 s) spinning.

⇒ **the board was never in `EXCEPTION_HALT`.** It was in a fault storm, and
anything the storm swallowed was swallowed for good. That is the difference
between a fault that reports itself and a fault that eats the evidence, and it
is a **defect in the handler**, not in the board.

## The frame does not read as a frame — and now we know why

The first exception reads:

```
EXCEPTION slot=4 pc=0x4801c106 cpsr=0x3500a000 sp=0x6038486c
```

The next 27 887 lines are the same shape, and their fields settle the matter:

* the field printed as **`cpsr`** holds **`0x6040ab08`** — a **code address**,
  and an address *inside the exception handler itself*;
* the field printed as **`pc`** holds a **stack address** that walks **down**
  by 0x10 on every line.

In a real ARMv7-A frame those two are the other way round: `PC` is a code
address and `CPSR` is a small flags word whose low five bits hold the mode
(`0x10`…`0x13`, `0x1e`, `0x1f`). ⇒ **the handler read the frame at the wrong
offsets**, and the values it printed under the names "pc" and "cpsr" are not
those things.

**⇒ the mechanism (`VERIFIED`).** This kernel **enables the FPU**:
`enable_fpu()` sets `CPACR = 0x00f0_0000` (CP10/CP11, full access) and
`FPEXC.EN = 1` (`0x4000_0000`) — the boot prints both, and the value
`vbar=0x00000000 cpacr=0x00f00000 sctlr=0x00c50078 fpexc=0x40000000` is in
**244** real captures and in every QEMU smoke run. On ARMv7-A the CPU pushes
the **extended** frame when the FPU is enabled in the interrupted context, and
the extended frame is **not** the basic one:

| word | basic frame | extended frame |
|---|---|---|
| 13 | `lr` | `lr_irq` |
| **14** | **`pc`** | **`sp_irq`** |
| **15** | **`cpsr`** | **`lr_svc`** |
| 16 | — | `sp_svc` |
| 17 | — | `sp_usr` |
| 18 | — | `lr_usr` |
| **19** | — | **`cpsr`** |
| 23 | — | **`pc`** |

⇒ reading the extended frame at the basic offsets yields **a stack address
where the PC should be** and **a code address where the CPSR should be** —
**exactly** what the board printed, 27 888 times. `E-137`'s claim that "the
faulting PC is word 14 and the interrupted CPSR is word 15, the same offsets in
the basic and in the extended frame" is **false**, and the board's own capture
is the proof.

## The fix

The handler now:

1. reads **both** layouts — word 14/15 (basic) and word 23/19 (extended);
2. keeps the one whose `CPSR` has a **valid mode** in its low five bits, and
   says which layout it used (`frame=basic` / `frame=extended`);
3. if neither or both qualify, prints **both candidates raw** and says
   `frame=ambiguous` — a wrong `pc` is worse than no `pc`;
4. **refuses to re-enter**: a flag makes a fault *inside* the handler print
   one line (`EXCEPTION nested — the handler faulted; the board stops`) and
   stop. The storm of 27 888 exceptions becomes one line.

## What is still open

* **Where the hand-over faulted.** The first exception's `pc` is `0x4801c106`
  — **2 mod 4**, not a legal ARM instruction address — so it is not an
  instruction pointer, and the frame does not say where the stub touched
  memory. The stub's own faulting address stays `UNKNOWN` until a frame that
  reads as a frame says so. (`E-293` quoted the same fault as
  `pc=0xc025c106`; the capture's own bytes say `0x4801c106`. Both are 2 mod 4
  and both are above `0x1000_0000`, so `E-293`'s conclusion — *the CPU was
  not executing the factory's stub* — stands, and its number was a
  transcription.)
* **Which image was running.** In 27 883 of the lines `pc − sp = 0x48`
  exactly. **Every archived image** reads `frame + 0x38` and `frame + 0x3c` —
  checked by disassembling the vector table → `Vector04` → `exception_entry`
  in **ten** archived kernels (`board5`, `board6`, `board7`, `board8`,
  `board9`, `board10`, `board10b`, `board11`, `board11b`, `board12`,
  `board13`) — and that code would print `pc − sp = 0x38`. ⇒ **the image that
  ran on 2026-11-11 is not in `~/backups`**, and the manifest does not
  describe what was actually on the board. `UNKNOWN`.
* **The QEMU model cannot rehearse the frame at all.** `E-138` already
  established it: QEMU's A/R-profile AArch32 model **does not push an
  exception frame** for an exception taken from EL1, so under the emulator the
  handler's `PC`/`CPSR` fields read leftovers from the interrupted stack. ⇒
  the frame's reading can only be checked **on the board**; what *can* be
  checked here is the **decision** — which candidate is self-consistent — and
  that is a unit test in the library (`firmware/kernel/src/frame.rs`), whose
  cases include the board's own captured numbers.
  A **second** QEMU fact: the model's PL011 takes the handler's writes and
  shows **nothing** — not with the port as the boot left it, and not with the
  port brought up again — and the machine ends in the model's watchdog reset
  loop. The board's own port has no such problem (the capture carries the
  handler's lines). ⇒ that reason is `UNKNOWN`.
* **A data abort cannot be rehearsed under QEMU at all**: the model answers a
  read from an unmapped address with **zero** instead of aborting. (An
  **undefined instruction** does abort — but with no frame pushed, `E-138`.)

## Method notes

* The capture's **lines** are 27 934; the raw log's searchable text carries
  almost none of them (`E-314`). Every number above was read through
  `scripts/capture_lines.py`.
* The frame's offsets were read **out of the binaries**, not out of the
  source: the vector table at `0x60408000` → `Vector04` → `exception_entry`
  → the two `ldr` instructions (`[r0, #0x38]`, `[r0, #0x3c]`).
* The short kernel strings (`EXCEPTION slot=`, `TB176FL-HANDOVER`, …) are
  **not** in the image as literals: the compiler unrolls `write_str` into
  `mov r1, #0x45` ('E'), `mov r1, #0x58` ('X'), … So `strings` on the image
  finds neither the handover line nor the exception line, and **their absence
  from the binary is not a defect**. (It cost an hour to believe otherwise.)
