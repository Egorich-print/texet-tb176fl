# EBC IRQ: receiving and acknowledging the frame-done interrupt

**Status:** 2026-11-09 · static analysis of the factory kernel carved from this
board's own firmware (`research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img`)
· no hardware access, no flashing. Factory citations are **kernel-file offsets**
(`VA = offset + 0xC0408000`).

---

## §0 The one-paragraph answer

Receiving the EBC's frame-done interrupt needs four things; the project has one.
(1) An interrupt controller: the board has a **GIC**, programmed by the factory
kernel at physical **`0x1012E000`** (distributor) and **`0x1012C000`** (CPU
interface) — *VERIFIED* from that kernel's iomap table, *CORROBORATED* by the
RK2918 tree, not measured on silicon. (2) A working vector: our table already
branches to `Vector06` at `VBAR+0x18` (`firmware/kernel/src/vectors.rs:45`),
the correct ARMv7-A IRQ slot — but the handler it reaches
(`firmware/kernel/src/main.rs:250`) prints `EXCEPTION slot=6` and halts, so an
IRQ today is a fatal stop. (3) A correct ARMv7-A IRQ entry: the CPU enters IRQ
mode **without pushing a frame**, so the handler must switch to SVC mode, build
the frame itself, read `GICC_IAR`, and return through `SPSR`; the factory's
`__irq_svc` (file `0x28A80`) is the reference shape. (4) The factory's
completion contract: the handler reads `REG 0x3C`, tests **bit 1 (`0x02`)** for
frame-done, acks bits `0x40/0x80/0x100/0x10`, then sets a flag word and wakes
a **waitqueue** — no semaphore, no polling. Confidence: **high** on the
factory's behaviour, **medium** on the GIC semantics, **high** that the
project's model is wrong in two places (§4).

## §1 The controller

**Bases — VERIFIED (factory), CORROBORATED (tree), NOT MEASURED on silicon.**
The factory kernel's iomap table `rk29_io_desc` holds 16-byte rows
`{virtual, physical>>12, size, flags}`:

| row | virtual | physical | file |
|---|---|---|---|
| GIC CPU interface | `0xFEB2C000` | **`0x1012C000`** | `0x1E908` |
| GIC distributor | `0xFEB2E000` | **`0x1012E000`** | `0x1E918` |

The same table maps UART1 at physical `0x20060000` (`0x1E978`) — the board's
console (`E-223`) — so the encoding is confirmed by a known row.
`machine_rk29_init_irq` (file `0x63D4`) passes those virtual addresses to
`gic_dist_init` / `gic_cpu_init`. That **contradicts**
`docs/hardware/SOC-REGISTER-MAP.md:40` ("Interrupt controller … base UNKNOWN")
and agrees with the RK2918 tree's `RK29_GICPERI_PHYS`
(`research/rk29-reference/RK2918-PERIPHERAL-MAP.md:84`).

**Offsets — VERIFIED from the factory kernel's own GIC driver** (`gic_dist_init`
file `0x4C08`, `gic_cpu_init` `0x1B53C`, `gic_unmask_irq` `0x31D48`,
`gic_mask_irq` `0x31DC4`, `gic_ack_irq` `0x31E40`):

| register | offset | evidence |
|---|---|---|
| `GICD_CTLR` / `GICD_ISENABLERn` / `GICD_ICENABLERn` | `+0x000` / `+0x100` / `+0x180` | `0x4C40`; unmask `+0x40<<2` (`0x31D98`); mask `+0x60<<2` (`0x31E14`) |
| `GICD_IPRIORITYR` / `GICD_ICFGRn` / `GICD_ITARGETSRn` | `+0x400` / `+0x800` / `+0xC00` | `0x4C94`, `0x4C74`, `0x4C54` |
| `GICC_CTLR` / `GICC_PMR` / `GICC_IAR` / `GICC_EOIR` | `+0x000` / `+0x004` / `+0x00C` / `+0x010` | `0x1B560`; `0x28AC8`; `0x31EBC` |

For **IRQ 47**: bank = `47>>5` = 1 → enable `0x1012E104` |= `0x0000_8000`;
config `GICD_ICFGR2` (`0x1012E808`) bits 31:30; target `GICD_ITARGETSR11`
(`0x1012E2C`) bits 31:24 = `0x01` (CPU 0). The factory programs ICFGR only
from `0x820` and ITARGETSR only `0xC08..0xC14`, so **IRQ 47's own config
register keeps its reset default** — *INFERRED* level-triggered, polarity
*UNKNOWN*.

## §2 The factory's handler

`rk29_ebc_irq` — file `0x19B918`, registered at file `0x19BCFC` as
`request_threaded_irq(irq=47, rk29_ebc_irq, thread_fn=NULL, flags=0x20, name,
dev)` — `0x20` is `IRQF_TRIGGER_LEVEL`. The number comes from
`platform_get_irq()` over the board's `ebc irq` resource
(`research/hardware/BOARD-DATA-RESOURCES.md:39` — start = end = 47).

```
19B92C  ldr  r1, [r3, #0x3c]   ; r1 = REG 0x3C  (IRQ_STATUS)
19B934  tst  r1, #2            ; <-- FRAME DONE = BIT 1 (0x02)
19B938  bic  r2, r2, #0x40     ; shadow at drvdata+0x118
19B948  str  r2, [r3, #0x3c]   ; store the shadow to REG 0x3C
19B9C0  beq  +0xb0             ; if bit 1 was CLEAR, skip
19B9C4  bl   rk29_ebc_irq_function
```

Bits `0x80`, `0x100` and `0x10` are set in the same shadow and stored in turn
up to `0x19B9C0`; the handler then clears bit `0x10` and writes `REG 0x50 =
0xFFFF` (`0x19B9E8`, `0x19B9FC`). So the status register is `REG 0x3C`, the
frame-done flag is **bit 1**, and status bits are cleared by writing the
software shadow (`drvdata+0x118`) back into that register.

**What the shadow holds (2026-11-10, `E-270`).** It is the word the frame's
**ending** wrote to `REG 0x3C` — the ending stages it in `drvdata+0x118` and
then stores it to the register (file `0x19AAEC`/`0x19AAF4` for the
whole-page form, `0x19ABCC`/`0x19ABD4` for the count form). The acknowledge
ORs the bits `0x40`, `0x80`, `0x100` and `0x10` into it and writes the
accumulated shadow each time, then clears `0x10` and writes once more. The
five words therefore follow from the ending's control word:

| ending | control word | the acknowledge's five words |
|---|---|---|
| whole page | `0x8028` | `0x8068`, `0x80E8`, `0x81E8`, `0x81F8`, `0x81E8` |
| count = 10 | `0x1428` | `0x1468`, `0x14E8`, `0x15E8`, `0x15F8`, `0x15E8` |

⚠ The whole-page shadow carries **no bit 8**, so ORing `0x100` into it gives
`0x81E8` — not `0x90E8`. `VERIFIED` (the handler's own instructions); what
the four acked bits *mean*, and what bit 1 means beyond "the factory tests
it", is `UNKNOWN`.

`rk29_ebc_irq_function` (file `0x19B7EC`) then sets the **completion flag
`drvdata[0x30] = 1`** (`0x19B88C`) and calls `__wake_up_sync` on the waitqueues
at `0xC0903C60` and `0xC0903C70` (`0x19B8C8`, `0x19B8DC`). **No semaphore, no
`complete()`.** The waiter is `ebc_thread` (file `0x19AC84`), which loops
`prepare_to_wait` / `schedule` / re-test of `drvdata[0x30]` (`0x19AEC0`–
`0x19AEF4`) and then `finish_wait` (`0x19AF00`). The handler does not call back
into the driver — it *is* the driver's completion path.

## §3 Our vector table

`firmware/kernel/src/vectors.rs:36-55` holds 16 branches; slot 7 (`0x18`, IRQ)
is `b Vector06` — the correct ARMv7-A offset. But `Vector06` is
`vec_handler!(Vector06, 6)` (`firmware/kernel/src/main.rs:250`), a naked
trampoline that passes `sp` to `exception_entry`, which prints
`EXCEPTION slot=6 …` and halts (`main.rs:280-307`). In IRQ mode the CPU pushes
**no** exception frame, so `mov r0, sp` hands over the interrupted SVC stack
pointer, not a frame; and there is no interrupt controller at all (`E-237`:
`[05] TIMER_READY pending`).

A correct entry must switch to SVC mode (`cps #0x1F`), build the frame in
software, read `GICC_IAR` (`+0x0C`) and reject the spurious value `0x3FD`,
dispatch, write `GICC_EOIR` (`+0x010`) with the id, then `msr spsr_fsxc`,
`clrex`, and `ldm … pc` with the `^` (restore mode). The factory does exactly
this in `__irq_svc` (file `0x28A80`): `ldr r5,[pc,#0x4c]` → `0xFEB2C000`,
`ldr r6,[r5,#0xc]` (`0x28AC8`), spurious compare (`0x28ACC`), `msr
spsr_fsxc,r4` (`0x28B0C`), `ldm sp,{…,pc}^` (`0x28B14`).

## §4 Polling vs interrupt

The factory **waits**; it never polls `REG 0x3C`, which is read exactly once
per interrupt (the bit-1 test) and written, never read in a loop.

The project's `program_frame_go` (`crates/platform-rk29/src/ebc.rs`) —
`IRQ_STATUS` ← the ending's control word, `DSP_CTRL` ← the shadowed word,
`TOP_CTRL` ← the top control word with bit 0 clear, `LINE_COUNT` ← `0xFFFF`,
`TOP_CTRL` ← the top control word with bit 0 set — is therefore a **start
sequence**, not a poll loop. The poll loop is `MmioBackend::wait_irq`
(`crates/platform-rk29/src/backend.rs`), a spin on `REG 0x3C` that never reads
`GICC_IAR`, never writes `GICC_EOIR` and never acks.

**Two corrections the factory forces on the project.** (i) The frame-done bit
is **0x02**, not `0x10`: `regs.rs` names `IRQ_FRAME_DONE = 0x010`, but
`0x10` is one of the *acked* bits — the repo had seen the `0x02` bit without
naming it (`research/eink/EBC-FACTORY-DRIVER.md` item `C-4`), so the
simulator's fabricated completion (`backend.rs`) arms the wrong bit.
(ii) `ack_bit` modelled the shadow as "read the register", but the factory
keeps the shadow in `drvdata+0x118` and writes *that*; the register read is
only the bit-1 test.

**Both corrections are made (2026-11-10).** `regs::IRQ_FRAME_DONE` is
`0x002`, and the acknowledge now writes the **driver's own shadow** — the
word the frame's ending wrote to `REG 0x3C` — not a fresh register read
(`EbcDriver::acknowledge_frame`, `crates/platform-rk29/src/ebc.rs`; the
factory's bytes are in §2 and `E-270`).

**Frame duration: UNKNOWN.** The factory's only deadline is a backstop timer
whose expiry prints `frame timeout.` and force-completes through the same
`rk29_ebc_irq_function` (`rk29_ebc_frame_timeout`, file `0x19B8F8`). It is
armed with a sentinel, not a frame time (`mvn r0,#0xB0000000` →
`msecs_to_jiffies(0x4FFFFFFF)`, files `0x19AD50` / `0x19C5BC`), so the factory
effectively waits forever. The project's `full_refresh_ms = 1200` and friends
are typed-in placeholders, not measurements
(`docs/audit/SOFTWARE-GAP-AUDIT.md:136`).

## §5 What our kernel must implement

1. GIC bases `0x1012E000` / `0x1012C000` in `board.rs` — **known, not
   implemented** (recovered here; `SOC-REGISTER-MAP.md:40` still says UNKNOWN).
2. `GICC_CTLR = 1`, `GICC_PMR = 0xF0` — **known, not implemented**.
3. `GICD_ISENABLER1 |= 0x8000` (IRQ 47), after `GICD_ICFGR2` bits 31:30 and
   `GICD_ITARGETSR11 = 0x01000000` — **known, not implemented**; the ICFGR
   polarity is **unknown**.
4. Clear the CPSR `I` bit after arming — **known, not implemented**.
5. A real IRQ vector at `VBAR+0x18`: SVC switch, frame build, `GICC_IAR` read,
   dispatch, `GICC_EOIR` write, `SPSR` restore — the slot exists, the handler
   is fatal — **known, not implemented**.
6. An EBC handler: read `REG 0x3C`, test **bit 1**, ack `0x40/0x80/0x100/0x10`
   from a driver-held shadow, write `REG 0x50 = 0xFFFF`, set a completion
   flag, wake the waiting thread — **partly implemented** (2026-11-10,
   `E-270`): the **acknowledge** and the completion write are the factory's
   own bytes and are now written by the driver
   (`EbcDriver::acknowledge_frame` in `crates/platform-rk29/src/ebc.rs`, the
   five writes to `REG 0x3C` on the driver's own shadow, then
   `REG 0x50 = 0xFFFF`). **Still not implemented:** the real GIC-driven
   handler — the project still *polls* `REG 0x3C` in
   `MmioBackend::wait_irq` instead of taking the interrupt, and there is no
   completion flag and no thread wake-up.
7. Replace the `wait_irq` spin with "block until the handler set the flag" —
   **known, not implemented** (`backend.rs`).
8. Rename `IRQ_FRAME_DONE` from `0x010` to `0x002` — **implemented**
   (2026-11-10): `regs::IRQ_FRAME_DONE = 0x002` (§4).
9. EBC clock gating (`aclk_lcdc`, `hclk_lcdc`, `hclk_ebook`, `dclk_ebook`) —
   **known, not implemented**; no CRU driver exists.
10. A per-frame deadline — **unknown**; the factory has none.

## §6 Open questions

* **Trigger polarity of IRQ 47** — the factory never writes `GICD_ICFGR2`; the
  reset default is `0b00` (level, active-low) while its own ICFGR pattern for
  IRQs 8–27 is `0b01` (level, active-high). Only hardware settles it.
* **What `REG 0x3C`'s control words (`0x28`, `0x8028`, `(n<<9)|0x28`) mean** —
  the same register is a status/ack *and* a control register; the frame-done
  test is bit 1, but the whole-word writes stay `INFERRED`.
* **A real frame time** — needs the device.
