# The factory's frame ending — two forms, one formula (2026-11-10)

**Question.** The board's E-Ink controller has never actually driven a frame:
our driver programs it, but the glass has not moved. A read-only comparison of
the factory kernel against our driver found that our frame path's **closing
control writes** are not the factory's. What does the factory write at the
end of a frame — which registers, in which order, with which values — and
what did we write instead?

**Answer.** The factory ends a frame with **five** writes, in one order, and
it has **two** ways of filling them: the **whole-page** form and the **count**
form. **One formula covers both.** Our driver wrote **seven** writes and
started with the whole-page words **unconditionally** — so on the board path
(count = 10) it armed the controller with a chunk count of **63** and gave it
**two** "go" pulses with those wrong words before the correct ones arrived.

**Status: the driver is fixed and both endings are pinned.** The change is
`crates/platform-rk29/src/ebc.rs` (`program_frame_go`); the tests are
`firmware/drivers/tests/frame_tail.rs`,
`firmware/drivers/tests/panel_golden.rs` and the crate's own unit test; the
golden trace is `tests/golden/panel-sequence.txt`. What the bits *mean* is
still `UNKNOWN` — §5.

**The factory binary.** `kernel_0.Image`, SHA-256
`8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c`, loaded
at base VA `0xC0408000` — so **file offset = VA − 0xC0408000**. The
disassembly below is ARM (`capstone`, `CS_MODE_ARM`); the helper that
produced it annotates the pc-relative literal pools.

---

## 1. What the defect was

Our driver's `program_frame_go` wrote, unconditionally and in this order:

| # | register | value | what it should have been |
|---|---|---|---|
| 1 | `REG 0x3C` | `0x8028` | the ending's own control word |
| 2 | `REG 0x08` | the shadow with bit 27 set | the ending's own DSP word |
| 3 | `REG 0x00` | `0xFD` | the ending's first word — **bit 0 clear** |
| 4 | `REG 0x50` | `0xFFFF` | the ending's line count |
| 5 | `REG 0x00` | `0xFD` | the ending's second word — **bit 0 set** |
| 6 | `REG 0x3C` | the tail's control word | — |
| 7 | `REG 0x00` | the tail's top control word | — |

The first five writes are the factory's **whole-page** ending, so on a frame
that takes the **count** ending they are wrong twice over: the wrong control
word (`0x8028` instead of `(count << 9) | 0x28`) and the wrong DSP word
(bit 27 set instead of cleared). And the **first** `REG 0x00` word — the one
with bit 0 **clear**, which the factory always writes — was never written at
all: the driver went straight to `0xFD`.

So the controller was armed with a chunk count of **63** (`0x8028` is
`(64 << 9) | 0x28`, i.e. the count-64 form) and pulsed **twice** with it.

---

## 2. The factory's ending — the bytes

### 2.1 The whole-page ending (file `0x19AAE4`…`0x19AB74`)

```
c05a2ae8  movw r2, #0x8028
c05a2aec  str  r2, [r4, #0x118]        ; the control word, staged in the shadow
c05a2af4  str  r2, [r3, #0x3c]        ; REG 0x3C = 0x8028
c05a2b00  bic  r2, r2, #0x8000000      ; the DSP shadow: bit 27 cleared
c05a2b04  str  r2, [r4, #0xe4]
c05a2b0c  orr  r2, r2, #0x8000000      ; ... and set again
c05a2b10  str  r2, [r4, #0xe4]
c05a2b18  str  r2, [r3, #8]            ; REG 0x08 = shadow | bit 27
c05a2b24  bic  r2, r2, #0xfc           ; the top-control shadow: bits 7:2 cleared
c05a2b28  str  r2, [r4, #0xdc]
c05a2b30  orr  r2, r2, #0xfc           ; ... and set to one
c05a2b34  str  r2, [r4, #0xdc]
c05a2b3c  str  r2, [r3]                ; REG 0x00 = 0xFC   (bit 0 clear)
c05a2b40  movw r3, #0xffff
c05a2b50  str  r2, [r3, #0x50]         ; REG 0x50 = 0xFFFF
c05a2b5c  bic  r2, r2, #1              ; the top-control shadow: bit 0 cleared
c05a2b60  str  r2, [r4, #0xdc]
c05a2b68  orr  r2, r2, #1              ; ... and set again
c05a2b6c  str  r2, [r4, #0xdc]
c05a2b74  str  r2, [r3]                ; REG 0x00 = 0xFD   (bit 0 set)
```

**The ending is five writes**: `REG 0x3C`, `REG 0x08`, `REG 0x00`,
`REG 0x50`, `REG 0x00`. The `REG 0x00` word is written **twice** — the first
time with bit 0 **clear**, the second with bit 0 **set**. `VERIFIED`
(instruction by instruction).

### 2.2 The count ending (file `0x19ABB4`…`0x19AC64`)

```
c05a2bb4  ldrb r0, [r4, #4]            ; the runtime count (ebc_info[4])
c05a2bbc  cmp  r3, r0, lsl #4          ; the copy loop's bound: count << 4 words
c05a2bc0  blt  #0xc05a2ba4            ;   -> the copy loop
c05a2bc4  lsl  r0, r0, #9
c05a2bc8  orr  r0, r0, #0x28
c05a2bcc  str  r0, [r4, #0x118]
c05a2bd4  str  r3, [r1, #0x3c]         ; REG 0x3C = (count << 9) | 0x28
c05a2be0  bic  r2, r2, #0x8000000      ; the DSP shadow: bit 27 cleared ...
c05a2be4  str  r2, [r4, #0xe4]         ;   ... and KEPT cleared
c05a2bf4  str  r2, [r3, #8]            ; REG 0x08 = shadow & !bit 27
c05a2bfc  ldr  r1, [r4, #0xdc]         ; the top-control shadow
c05a2c00  sub  r2, r2, #1              ; count - 1
c05a2c08  bic  r1, r1, #0xfc           ; bits 7:2 cleared
c05a2c0c  str  r1, [r4, #0xdc]
c05a2c10  lsl  r2, r2, #2              ; (count - 1) << 2
c05a2c18  and  r2, r2, #0xff
c05a2c1c  orr  r2, r2, r1
c05a2c20  str  r2, [r4, #0xdc]
c05a2c28  str  r2, [r3]                ; REG 0x00 = ((count-1) << 2) & 0xFF | (shadow & !0xFC)
c05a2c2c  movw r3, #0xffff
c05a2c3c  str  r2, [r3, #0x50]         ; REG 0x50 = 0xFFFF
c05a2c48  bic  r2, r2, #1              ; the top-control shadow: bit 0 cleared
c05a2c4c  str  r2, [r4, #0xdc]
c05a2c54  orr  r2, r2, #1              ; ... and set again
c05a2c58  str  r2, [r4, #0xdc]
c05a2c60  str  r2, [r3]                ; REG 0x00 = that word | 1   (bit 0 set)
```

The **same five writes**, the **same order**. The differences from §2.1 are
the control word (`(count << 9) | 0x28`), the DSP word (bit 27 **cleared**,
not set) and the first `REG 0x00` word (the count field in bits 7:2).
`VERIFIED`.

### 2.3 Which one the factory takes

The branch is at file `0x19AAA8`…`0x19ABB8`:

```
c05a2aa8  ldrb r2, [r4, #4]            ; the count
c05a2ab0  cmp  r2, #0x40              ; 64
c05a2ab8  bls  #0xc05a2b94            ; count <= 64  -> the COUNT ending
c05a2abc  add  r2, r3, r2, lsl #12    ; count > 64   -> the whole-page copy
...                                    ;   (0x1000 bytes into the EBC's aperture)
c05a2ae4  ...                        ;   and then the WHOLE-PAGE ending
c05a2b80  sub  r2, r2, #0x40          ; the count, less the 64 chunks just copied
c05a2b84  strb r2, [r4, #4]
c05a2b88  add  r3, r3, #1             ; the page counter
```

So the **remaining** count decides: 64 or less → the count ending; more →
one page is copied and the whole-page ending is written, the count is
reduced by 64, and the routine returns. `VERIFIED`.

The **mode** decides which routine runs at all. The factory's frame routine
dispatches on the mode id through a 13-entry table at file `0x19A7DC` (VA
`0xC05A27DC`), loaded with `ldrls pc, [pc, r3, lsl #2]`:

| mode ids | goes to | ending |
|---|---|---|
| 1–8, 10, and any id > 12 | `0xC05A2A6C` (file `0x19AA6C`) | the **count** / **whole-page** ending of §2.1–§2.2 |
| 0 | `0xC05A2810` (file `0x19A810`) | the *convergence* ending of §2.4 |
| 9 | `0xC05A28C8` (file `0x19A8C8`) | the *convergence* ending of §2.4 |
| 11, 12 | `0xC05A295C` (file `0x19A95C`) | the *convergence* ending of §2.4 |

The mode this firmware drives — `EPD_FULL_GC16`, **mode 2** — is in the first
row: it takes the count/whole-page ending. `VERIFIED`.

⚠ An earlier revision of this project's model claimed the split was "the
mode-group path belongs to modes 0, 9, 11, 12". The disassembly does not
support that: **those** modes are the ones with the *other* ending (§2.4).
The count is what decides between §2.1 and §2.2.

### 2.4 The third shape — the convergence modes (file `0x19A9EC`…`0x19AA64`)

Modes 0, 9, 11 and 12 end differently:

```
c05a29ec  bic  r2, r2, #0x8000000      ; the DSP shadow: bit 27 cleared
c05a29f4  str  r2, [r4, #0xe4]
c05a2a00  orr  r2, r2, #0x8000000      ; ... and set again
c05a2a0c  str  r2, [r3, #8]            ; REG 0x08 = shadow | bit 27
c05a2a18  bic  r2, r2, #0xfc           ; the top-control shadow: bits 7:2 CLEARED
c05a2a1c  str  r2, [r4, #0xdc]
c05a2a2c  str  r2, [r3]                ; REG 0x00 = shadow & !0xFC   (bit 0 as it was)
c05a2a30  movw r3, #0xffff
c05a2a40  str  r2, [r3, #0x50]         ; REG 0x50 = 0xFFFF
c05a2a4c  bic  r2, r2, #1
c05a2a58  orr  r2, r2, #1
c05a2a64  str  r2, [r3]                ; REG 0x00 = shadow | 1
```

Here the first `REG 0x00` word has bits 7:2 **cleared** (`& !0xFC`), not set
(`| 0xFC`) — so with a zero shadow the two words are `0x00` and `0x01`. The
mode-0 path additionally writes `REG 0x3C = 0x28` before this block (file
`0x19A8B0`…`0x19A8C0`). `VERIFIED`.

This project drives mode 2, so this shape is **not** what our driver writes —
it is recorded here because the old model's claim about "modes 0, 9, 11, 12"
came from it, and because a future mode would need it.

---

## 3. One formula covers both

| | `REG 0x3C` | `REG 0x08` | `REG 0x00` (1st) | `REG 0x50` | `REG 0x00` (2nd) |
|---|---|---|---|---|---|
| whole page | `0x8028` | shadow **\|** bit 27 | `0xFC` | `0xFFFF` | `0xFD` |
| count = 10 | `0x1428` | shadow **&** !bit 27 | `0x24` | `0xFFFF` | `0x25` |

* `(10 << 9) | 0x28 == 0x1428`, `((10 - 1) << 2) & 0xFF == 0x24`,
  `0x24 | 1 == 0x25`.
* `(64 << 9) | 0x28 == 0x8028`, `((64 - 1) << 2) & 0xFF == 0xFC`,
  `0xFC | 1 == 0xFD`.

**A count of 64 gives the whole-page words** — the two endings are one
expression, and the split is the count, not the mode id. `VERIFIED`.

The shadow's value in `REG 0x00` is the factory's own running shadow
(`ebc_info[0xDC]`), which the ending both reads and updates. On this board it
starts at 0, so the words are the plain constants above (`INFERRED`: the
field is written **only** by these endings — a scan of the whole EBC driver
(`file 0x199000`…`0x19F000`) finds no other access to offset `0xDC` — and the
block is zeroed when the driver is set up).

---

## 4. The corrected sequence

`crates/platform-rk29/src/ebc.rs`, `program_frame_go` — five writes, in the
factory's order:

```rust
hal.write_reg(regs::IRQ_STATUS, tail.irq_control())?;            // REG 0x3C
hal.write_reg(regs::DSP_CTRL, tail.dsp_ctrl_word(dsp_shadow))?;   // REG 0x08
hal.write_reg(regs::TOP_CTRL, tail.top_control() & !1)?;          // REG 0x00, bit 0 clear
self.program_line_count(hal)?;                                   // REG 0x50 = 0xFFFF
hal.write_reg(regs::TOP_CTRL, tail.top_control())?;               // REG 0x00, bit 0 set
```

The driver's own **preparation** writes (the scan block, the `REG 0x04`
scan-control write, the window block, the image address pair) are **not** the
factory's per-frame order — the factory writes the scan/window block at probe
time and `REG 0x04` at power-up. They are described in
`research/eink/EBC-REFRESH-SEQUENCE.md`; the golden trace
(`tests/golden/panel-sequence.txt`) is *our* driver's sequence, whose closing
ending is the factory's.

**What this changes in the numbers.** The driver's sequence for one full
refresh is now **31** writes (13 preparing the panel, 7 pointing the EBC at
the frame, 5 for the ending, 5 for the factory's **acknowledge** and 1 to
complete it) — it was 28. The golden, the kernel's own `is_factory_sequence`
check and the QEMU smoke test's expected offset vector follow.

The **acknowledge** is the factory's too: five writes to `REG 0x3C` on the
driver's own shadow — the word the ending wrote there — and then
`REG 0x50 = 0xFFFF`. See `research/eink/wave3/EBC-IRQ.md` §2 and `E-270`.

---

## 5. What is still UNKNOWN

| # | question | state |
|---|---|---|
| 1 | **What bit 27 of `REG 0x08` means.** The factory sets it on the whole-page ending and clears it on the count ending; the project's model copies that. Whether it is a "page present" flag, a "phase mode" flag or something else is not known. | `UNKNOWN` (`research/unknown-aspects-wave2/EBC-DSP-0x1000.md` §7) |
| 2 | **What bit 0 of `REG 0x00` means.** The factory writes that word twice — first with bit 0 clear, then with bit 0 set — and the second write is the one that starts the frame. That bit 0 is a "go" trigger is `HYPOTHESIS`; it is the only difference between the two words. | `HYPOTHESIS` |
| 3 | **What the count counts.** It is a **runtime** byte (`ebc_info[4]`), measured in 64-byte chunks — the factory's copy loops move `count << 6` bytes. That it is the number of *phases* the frame drives is `INFERRED` (this project takes it from the vendor's phase count). | `INFERRED` |
| 4 | **Whether the factory's first `REG 0x00` word is always bit-0-clear.** It is `shadow & !0xFC` (plus the count field), and the shadow is a *running* value that the previous ending left with **bit 0 set**. On a freshly probed board it is 0, so the first word is bit-0-clear (`0xFC` / `0x24`); on the **second** frame the factory's own first word would already carry bit 0. Our driver always writes the bit-0-clear form. | `UNKNOWN` (the observed sequence of a *second* frame is not captured) |
| 5 | **Whether the glass moves now.** The whole point of this fix is the ending; it has not been tried on the board. | `BLOCKED_HARDWARE` |

---

## 6. Where the code and the tests are

| what | where |
|---|---|
| the ending | `crates/platform-rk29/src/ebc.rs` — `program_frame_go`, `FrameTail` |
| the acknowledge | `crates/platform-rk29/src/ebc.rs` — `acknowledge_frame`, `ack_bit` |
| the register map | `crates/platform-rk29/src/regs.rs` — `TOP_CTRL`, `IRQ_STATUS`, `DSP_CTRL_PAGE_BIT`, `IRQ_CTRL_GROUP` |
| the driver's own tests | `firmware/drivers/tests/frame_tail.rs` (both endings and both acknowledges, write for write), `firmware/drivers/tests/panel_golden.rs` (the whole trace) |
| the crate's own tests | `crates/platform-rk29/src/ebc.rs` — `the_frame_ending_is_the_factorys_five_writes`, `the_acknowledge_is_the_factorys_five_writes` |
| the golden trace | `tests/golden/panel-sequence.txt` |
| the kernel's own check | `firmware/kernel/src/display.rs` — `is_factory_sequence` |
| the boot smoke test | `scripts/run-qemu-smoke.sh` — `EXPECTED_SEQ` |
| the acknowledge's note | `research/eink/wave3/EBC-IRQ.md` §2, §5 |
| the evidence entries | `research/EVIDENCE-INDEX.md` — `E-269` (the ending), `E-270` (the acknowledge) |
