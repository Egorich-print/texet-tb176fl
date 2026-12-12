# Emulator plan — settling the EBC and panel questions without the device

> **Update, 2026-12-12:** The [illuminated test](BOARD83-STATUS.md) supersedes
> the original “glass never moves” premise. See the [Home report](../reports/home-2026-12-12/REPORT.md)
> for the remaining spatial question and the hardware stop.

**Status:** design note, 2026-12-10. Nothing here was run: no image built, no
byte written, the board untouched. This file is the deliverable and the only
file changed.

**The situation.** The kernel drives the EBC: a diagnostic four-quadrant frame
is byte-exact on the board (`crc_cur=0x85240654`), the controller reports
frame-done, the front light and console work — and the glass never moves
(`docs/MISSION-STATE.md` §144–§146, `docs/board83-handoff.md`). Three
questions remain, all about *semantics*, not missing bytes.

Verdicts are graded **SETTLED** (one reading survives every archived byte, the
others fail a test), **NARROWED** (two survive; the stage emits the single
separating observation) or **NEEDS-SILICON** (no archive decides it — say so).
A stage may end in the middle grade; none may pick a favourite.

| # | question | verdict this plan can reach |
|---|---|---|
| **Q1** | what the DSP consumes from `REG 0x24`/`0x28`; how `0x2C = 896 \| (600<<16)` maps lines to pixels | **SETTLED by archive + model** if one reading survives four constraints (Stage 2) |
| **Q2** | is the 96-px row remainder of an 896-px line clocked out | **SETTLED** as a consequence of Q1, or **NARROWED** to one observation |
| **Q3** | does `ENABLE = 0xAF` vs `0x3F` gate a rail the panel needs | **SETTLED** for which bits differ and who wrote them; rail *necessity* stays conditional (Stage 3) |

## 1. What the archive already fixes — the model must reproduce it

* **28 registers, factory values** (`research/eink/wave3/EBC-REGISTER-VALUES.md`
  §1); the seven that differ are the image pair, the address-with-flag and five
  closing control words.
* **Pixels come from DDR through `0x24`/`0x28`**; the 16 KiB aperture takes one
  4 KiB phase-table page per frame (`research/eink/wave3/EBC-IMAGE-BUFFER.md`
  §0–§2, `crates/platform-rk29/src/dspram.rs`).
* **`0x2C` = 896 lines of 600 px is the repo's *reading*, not a measurement**
  (`crates/platform-rk29/src/ebc.rs:218`); the vendor producer writes 600 rows
  of 448 B, no transpose, 48 B pad per row (`pack_mode1_payload`, `ebc.rs:286`),
  pool slot 268 800 B. Mode 1 uses the factory's pair, mode 0 `(buffer, 0)`
  (`ebc_register_update`, `0x19A1A8`–`0x19A1C4`).
* **Rail residues** `0xAF` up, `0x6F → 0x4F` down
  (`research/unknown-aspects-wave2/TPS65185-REGS.md` §2.2–§2.3); rail first,
  panel lines second (`VCOM-ORDER.md` §2.1); a GPIO 217 edge resets the part
  (`E-291`). **Corrected 2026-12-10:** this kernel does *not* re-assert the
  mask on the normal path — `ensure_rails_up` (`crates/platform-rk29/src/vcom.rs:861`)
  writes `0xAF` only when its first read has `power_good != 0xFA`, and every
  later `0xAF` write reads back `0x3F` (bit 7 clear, bit 4 set, `power_good`
  `0xFA`) on this board (`E-413`, `research/device/TPS65185-ENABLE-VECTOR.md`).
  So `0x3F` is the part's own answer to a `0xAF` write, not a lost mask — Stage 3
  must explain the read-back, not assume a missing write.

## 2. Three corrections this plan takes as given

1. **QEMU is `realview-pb-a8` (Cortex-A8), not `versatileab`** — the latter is
   ARM926EJ-S and faults on `movw` (`docs/adr/0007-…`,
   `scripts/run-qemu-smoke.sh:57`). That ADR also says QEMU cannot exercise the
   panel, so no EBC question is answered there: Stages 2–3 are host tests.
2. **`0xAF → 0x6F` does not "clear 0x40".** `0xAF ^ 0x6F = 0xC0` (bit 7 cleared,
   **bit 6 set**); `0x6F ^ 0x4F = 0x20` (bit 5 cleared). `0xAF ^ 0x3F = 0x90`:
   our pre-frame state clears bit 7 and **sets bit 4** — a different vector, not
   "the factory's minus two bits". Stage 1 must ask **whether any code writes
   `0x3F` at all**.
3. **The 96-px tail is a row remainder, not the frame tail** — the repo owns the
   latter (`firmware/drivers/tests/frame_tail.rs`, `EBC-FRAME-ENDING.md`); here
   it is the **row remainder**, so no test name collides.

---

## 3. Stage 1 — the contract trace (static, Capstone)

**Question.** Narrow Q1 and Q3a to facts: does any live path write the image
pair with a non-zero second word? Is `0x24`/`0x28` ever read back? Does any code
write `REG 0x01 = 0x3F` to the TPS65185? What does the frame path count?

**Model.** None — a trace of `kernel-from-device.bin` and of our driver through
`RecordingHal` (`firmware/drivers/src/hal.rs:29`); VA = offset + `0xC0408000`.

**Method.** Extend `tools/kernel-recover/disasm.py` (Capstone) with
`trace_ebc_contract.py`, built like `zip_emu_check.py`: a claim is accepted only
if the tool re-derives the instruction from the image. It walks every caller of
`ebc_image_addr_set`/`ebc_frame_start`/`ebc_register_update`, printing each
store to `0x24`/`0x28`/`0x2C`/`0x3C`/`0x08` with its offset; then
`papyrus_probe`/`tps65185_power_set`/`tps65185_vcom_set` and every I²C byte to
`0x68` registers `0x01`, `0x03`, `0x04`.

**Inputs.** `kernel-from-device.bin`;
`research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img`;
`system.img` → `/lib/hw/gralloc.rk29board.so` (`523f0e89…`, via
`tools/kernel-recover/extract-system-libs.py`);
`research/unknown-aspects-wave2/TPS65185-REGS.md` as the expected fixture;
`crates/platform-rk29/src/{regs,ebc}.rs` as the "ours" side.

**Acceptance (planned).** See [the static findings](../research/eink/DSP-CONSUMES-WHAT.md).
The original target was a generated `CONTRACT-TRACE.md` plus a JSON
fixture: every row carries a kernel-file offset the tool re-derives on each run
(a byte-drift check, as `recover_board_config.py` does), and the "ours" column
comes from running the driver through `RecordingHal`, not typing. Pass = three
yes/no answers: *second word ever non-zero on a live path*, *read-back ever
performed*, *`0x3F` ever written*.

**Cannot prove.** What the DSP does with the words; which rail any bit gates. A
"no" on `0x3F` is the stage's most valuable output: it turns Q3 from "which mask
do we need" into "what does the part report after an edge".

## 4. Stage 2 — the register-level EBC model (`crates/eink-emulator`)

**Questions.** Q1 in full, Q2 as its consequence.

**Why a new crate.** `crates/eink-simulator` models *ghosting for the UI pipeline*
behind `PanelBackend` (page → panel); the emulator runs controller → fetched
words → surface. Mixing them puts the ghosting model between frame and verdict.

**Model.** Three pure pieces: (1) an **address generator** over `0x2C`'s halves
and a base, emitting the fetched `(line, pixel, byte-address)` under each
candidate reading — *low half = lines* vs *pixels*, *line-major* vs *pixel-major*,
*stride 448* vs *300*; (2) a **4-bpp nibble reader**, first pixel low; (3) a
**surface writer** recording every clocked pixel as `(x, y, grey)`, so the
600×896 surface is an output, never an assumption.

**Inputs.** `target/board83-session/frame-gray4.bin`, `payload.bin`
(`0x259A2CFF`), `diag-payload.bin` (`0x85240654`), `diag-expected.png`;
`EBC-IMAGE-BUFFER.md` §1 (the 134 400-B transform buffer);
`crates/platform-rk29/src/ebc.rs` (`pack_mode1_payload`,
`refresh_footprint_bytes`) and `dspram.rs`. Prior art to supersede:
`run1/sim-A-intended.png` and `run1/sim-B-896x600.png` show two readings, but
**no script in the tree produces them** (grep finds no reference) — eyeballs, not
evidence. Stage 2 makes that comparison executable.

**Acceptance.** Enumerate the readings; require **exactly one** to satisfy all
four: (a) the payload is 268 800 B; (b) stride 448 B, as the vendor's NEON kernel
writes; (c) `0x2C`'s halves are used the way the factory's *code* uses them, not
the way a comment describes them; (d) the four-quadrant pattern lands as four
quadrants. One failing test per refuted reading, per the repo's convention
(`the_mode_one_payload_is_the_factories_own_tiling` already pins the losing
case). Q2 then falls out: if the survivor clocks 896 px per line, the row
remainder is fetched and its 48 B pad reach the panel; if 800, they do not — and
the test states which.

**If two survive**, the stage emits one discriminating pattern — a bar code whose
period is the row remainder, at the leading edge — and reports NARROWED. That is
one device observation, not a layout lottery: §145's measuring stick, aimed at
the one axis still open.

**Cannot prove.** That the fetch reaches the panel pins; the 637 ms frame time
(measured off the clock chain; out of scope).

## 5. Stage 3 — the panel and PMIC model (Q3)

**Question.** Which bits differ between `0xAF` and `0x3F`, **who put them
there**, and does the panel's waveform need what they gate?

**Model.** Three coupled machines, each honest about provenance: (1) the
**TPS65185 ENABLE vector**, 8 bits, each carrying a `provenance` field —
`datasheet`, `factory-code`, `unknown`; a bit is named **only** where a source
names it, so no invented rail names (`ADR 0009`); (2) the **edge rule** — a GPIO
217 transition resets the part to its documented vector (`E-291`), which makes
"we wrote `0xAF`, the log reads `0x3F`" reproducible *without* any code writing
`0x3F`; (3) a **rail-consumption model** — the decoded phase table
(`dspram.rs`: 54 phases × 16 levels for the `0xD1` row) says which phases drive
and which skip, and a drive phase needs the rails its levels imply.

**Inputs.** `research/unknown-aspects-wave2/{TPS65185-REGS,VCOM-RAIL,VCOM-ORDER}.md`;
`firmware/kernel/src/vcom_hw.rs:1165`–`1173` (our sequence) and `:2464` (the
re-assert); `run1/uart.log`, `run3/uart.log` — read as **lines** via
`scripts/capture_lines.py`, never grepped raw, since a line spans several adapter
reads (`E-314`); `WAVEFORM-SOURCE.md` and `waveform.rs` for phase counts.

**Acceptance.** Drive the model with **our** recorded I²C bytes and GPIO edges and
require it to print `enable = 0xAF` where our log prints `0xAF` and `0x3F` where
our log prints `0x3F` — the board's own capture reproduced from the code alone.
Then every differing bit has a provenance, and the model names the minimum set of
bits whose absence makes a panel receive a frame and not move, marking which the
datasheet proves and which stay `unknown`. If it cannot reproduce the log, that is
the verdict — our reading of the edge is wrong, and Stage 1's trace is where to
look.

**Cannot prove.** Rail voltages; whether the ink needs a rail at that instant;
whether `0x3F` (if a reset residue) also clears a bit the panel needs.

---

## 6. Ground rules

**Silicon-only:** the panel's pixels moving (a photograph decides it), rail
voltages and slew, waveform fidelity (the DSP microcode is not in the kernel),
IRQ timing under load. Every verdict above is "consistent with all archived
evidence", **never** "measured".

* **No device, no flash.** Rule 19.1 untouched: no image, no write, no `w`/`M`/`B`/`b`.
* **Kernel crates stay dependency-free** — the emulator is a host crate, so
  Capstone/Unicorn stay in `tools/` (`scripts/check-firmware-portability.sh`);
  QEMU stays a boot-path verifier only (`ADR 0007`).
* **Gate:** `scripts/check-mission-rules.sh`, `cargo test`, the kernel's 164 host
  tests, and the full `bash scripts/gate.sh` into a log file — never through a
  pipe.

## 7. Order of work and definition of done

1. **Stage 1** (one session): trace tool, fixture, three answers,
   `CONTRACT-TRACE.md` — it may already collapse Q3.
2. **Stage 2** (one to two): the crate, enumerated readings, one surviving test
   or the NARROWED bar pattern.
3. **Stage 3** (one): the two machines, the log-reproduction test, the
   differing-bit table with provenance.

## 8. Not done by this change

`docs/INDEX.md` and `docs/PROJECT-INVENTORY.md` are derived and go stale until the
next commit regenerates them. This session wrote this one file and nothing else.
