# The TPS65185 ENABLE register (`0x01`): every value this project has seen

Status: **provenance only**. No device was touched, nothing was built, no gate was
run. Every number below is either a byte this project's kernel read off the part
or a constant the factory kernel writes; no TPS65185 bit is named — `ADR-0009`
forbids that, and §3 says what stays undecided instead.

Sources: `target/board83-session/run1..run3/uart.log`, plus **eleven** earlier
captures (`target/board72-session` … `board81-session`, `board82-check.*`) — fourteen
sessions, one shape. Read as **lines**, never as a raw log:
`scripts/capture_lines.py` rebuilds them, because a `grep` over the raw log finds a
line's tail only when the pattern falls inside one 40-byte chunk (`E-314`).

## 0. What a value in this note is

`panel: rail …` is printed by `rail_ready` (`firmware/kernel/src/panel_hw.rs:666-694`)
from `VcomRail::registers()` → `Tps65185::read_registers`
(`crates/platform-rk29/src/vcom.rs:1107-1115`), which reads **each field through
`read_reg`**. No cached image is printed.

The two halves of a bracket are **not** symmetric: `before[stage]` is one read;
`after [stage]` is `ensure_rails_up()` (`vcom.rs:861-890`), which writes
`ENABLE = 0xAF` **only when its first read has `power_good & 0xFA != 0xFA`**, then
re-reads after 10 ms and, if still not good, after 50 ms more. ⇒ an `after` line is
**not** proof that a write happened: `before = after` means `0xFA` was already good
and the rail wrote nothing.

## 1. Every observed ENABLE value

| `enable` | stage | our traffic just before the read | exact line (board83 run1) |
|---|---|---|---|
| `0xA0` | `before[after power_on]` | `identify`: id read, `0x00` written (`vcom.rs:825-826`); `power_on`: `0x20`, then `0xAF` (`vcom.rs:905-908`), one read back | `[   79.347] panel: rail before[after power_on] revid=0x65 enable=0xA0 vcom1=0xAD vcom2=0x00 power_good=0x20` |
| `0xAF` | `after [after power_on]` | the **same** `0xAF` written once more by `ensure_rails_up`, read after 10 ms | `[   79.373] panel: rail after [after power_on] revid=0x65 enable=0xAF vcom1=0xAD vcom2=0x00 power_good=0xFA` |
| `0x00` | `before[after program]` | `program_vcom`: VCOM1 `0xAD`, VCOM2 `0x00`, VCOM2\|0x40 `0x40`, INT1 poll, then the enable line **low → 10 ms → high** (`vcom.rs:991-1002`) | `[   79.727] panel: rail before[after program] revid=0x65 enable=0x00 vcom1=0xAD vcom2=0x00 power_good=0x00` |
| `0x3F` | `after [after program]` | `0xAF` written by `ensure_rails_up`; the reported read is the later of its two (§3) | `[   79.807] panel: rail after [after program] revid=0x65 enable=0x3F vcom1=0xAD vcom2=0x00 power_good=0xFA` |
| `0x3F` (held) | `before/after [before frame]`, `[after settle]` | **nothing** — `0xFA` was good, so `ensure_rails_up` returned its first read | `[   80.376] panel: rail before[after settle] revid=0x65 enable=0x3F vcom1=0xAD vcom2=0x00 power_good=0xFA` |
| `0x3F` (after a full `power_on`) | `before/after [sweep]` (run3) | sweep step: `program_vcom`, then `power_on` `0x20`→`0xAF`, then 540 ms (`vcom_hw.rs:2438`, `2501`) | `[  113.149] panel: rail before[sweep] revid=0x65 enable=0x3F vcom1=0xAC vcom2=0x00 power_good=0xFA` |

Across the eleven board72–82 captures: `0xA0` ×11, `0xAF` ×11, `0x00` ×11, `0x3F`
×55. `chip[stage] int1=0x00 int2=0x00` at every stage of every capture — the part
reports **no** fault anywhere in this record.

**Never observed, and one lookalike.** `0x6F`/`0x4F` are the factory's power-off
residues (`research/unknown-aspects-wave2/TPS65185-REGS.md` §2.3) and this project's
`ENABLE_OFF_STAGE1/2` (`vcom.rs:246,252`), but **no capture shows them**: `power_off`
runs after the last `rail_ready`, and nothing reads the mask afterwards. `0x20` is a
factory *write* (`mask|0x20`, `vcom.rs:905`), never a read-back here; the
`power_good=0x20` in the first quoted line is register `0x0F`, not `0x01` (`0xFA`
good, `E-405`). And `enable` at `firmware/kernel/src/vcom_hw.rs:1715,1759,1788` is
the **I²C controller's** enable register — a six-bit clock divider (`& 0x3F`, default
`0x3F` at `:2055` and `i2c_scan.rs:887`) — a different chip with the same word. Do
not merge the two.

## 2. XOR deltas — arithmetic only

Bit membership: `0xAF` {7,5,3,2,1,0} · `0xA0` {7,5} · `0x3F` {5,4,3,2,1,0} ·
`0x6F` {6,5,3,2,1,0} · `0x4F` {6,3,2,1,0} · `0x20` {5} · `0x00` {}.
Each row is written one way; the reverse swaps *set* and *cleared*.

| pair | xor | bits 0→1 (set) | bits 1→0 (cleared) |
|---|---|---|---|
| `0xAF`→`0x3F` | `0x90` | 4 | 7 |
| `0xAF`→`0x6F` | `0xC0` | 6 | 7 |
| `0xAF`→`0x4F` | `0xE0` | 6 | 7, 5 |
| `0xAF`→`0x20` | `0x8F` | — | 7, 3, 2, 1, 0 |
| `0xAF`→`0x00` | `0xAF` | — | 7, 5, 3, 2, 1, 0 |
| `0x3F`→`0x6F` | `0x50` | 6 | 4 |
| `0x3F`→`0x4F` | `0x70` | 6 | 5, 4 |
| `0x3F`→`0x20` | `0x1F` | — | 4, 3, 2, 1, 0 |
| `0x3F`→`0x00` | `0x3F` | — | 5, 4, 3, 2, 1, 0 |
| `0x6F`→`0x4F` | `0x20` | — | 5 |
| `0x6F`→`0x20` | `0x4F` | — | 3, 2, 1, 0 |
| `0x6F`→`0x00` | `0x6F` | — | 6, 5, 3, 2, 1, 0 |
| `0x4F`→`0x20` | `0x6F` | 5 | 3, 2, 1, 0 |
| `0x4F`→`0x00` | `0x4F` | — | 6, 3, 2, 1, 0 |
| `0x20`→`0x00` | `0x20` | — | 5 |

Observed-only delta: `0xA0`→`0xAF` = `0x0F` (set 3, 2, 1, 0; nothing cleared) — the
**same write, twice**, ten milliseconds apart. Structure of the observed set: bit 6
is set in **no** observed value (only in the factory's off-residues); bit 4 **only**
in `0x3F`; bit 7 only in `0xA0`/`0xAF`; bits 3,2,1,0 in every non-zero value.

## 3. Where a `0x3F` could come from

Every write this tree makes to register `0x01`, exhaustively:

| value | where | function |
|---|---|---|
| `0x00` | `vcom.rs:825-826` | `identify` — the cached mask zeroed, written after the id read |
| `cached \| 0x20` (fresh part ⇒ `0x20`) | `vcom.rs:905-906` | `power_on` |
| `0xAF` | `vcom.rs:907-908` | `power_on`, then one read back |
| `0xAF` | `vcom.rs:868` | `ensure_rails_up`, when `power_good` is not `0xFA` |
| `0x6F`, `0x4F` | `vcom.rs:919-920`, `924-925` | `power_off` |

**Nothing in the tree writes `0x3F`.** The literal lives only outside this rail:
`rtc.rs:141-142`, `waveform.rs:2674`, and the I²C divider defaults of §1. Candidates:

1. **The part re-forms the mask itself.** `0xAF` carries bit 7; on the boot's first
   `power_on` the same `0xAF` write read back `0xAF` (and `0xA0` a moment
   earlier), while every later `0xAF` write reads back `0x3F` 60 ms or 540 ms
   later, with `power_good` risen `0x20`/`0x00`→`0xFA`. Direction: bit 7 clears,
   bit 4 sets. The notes cite the datasheet for bit 7 as the sequence's execute bit
   (`research/unknown-aspects-wave2/VCOM-ORDER.md` §8) — **cited, not decided here**.
2. **A sequence that aborted and rewrote its own mask** (`VCOM-ORDER.md` §8,
   candidate 2). *Against:* `int1=0x00 int2=0x00` at every stage; the part never
   says a rail failed.
3. **A divergent read of `0x01`.** *Against:* `revid=0x65` and `vcom1=0xAD` (code
   173, printed as `mv=1730` in the sweep) ride in the same tuple and are stable —
   the path is sound for the neighbouring registers.
4. **A second writer on the bus.** None in the tree, and the factory kernel is not
   running; the only GPIO move near the `0x00` is our own edge (`vcom.rs:991-1002`),
   and `power_up_panel` drives 186/152/209 only
   (`crates/platform-rk29/src/bringup.rs:1239-1240`) — **not** 217.
5. **The divider's all-ones default leaking in** — a reading error, not a candidate
   (that `0x3F` is the controller's `0x28`, §1).

**What the archive does not decide:** whether `0x3F` means "sequence complete" or
"accepted and still running"; what bit 4 up / bit 7 down mean beyond the single
datasheet-cited `ACTIVE` bit; which rails either mask selects on this PCB
(`Q-007`); whether the byte comes from the part or from our own read; which of
`ensure_rails_up`'s two reads answered (the bracket lasts 26 ms on the first and
80 ms on the second, and the line names neither); and whether `0x6F`/`0x4F` ever
reach this board, since nothing read the mask after `power_off`.

## 4. Acceptance: what a host model must reproduce to be believed

For one drive of the board83 build, in this order, from a **fresh** part:

1. `0xA0` with `power_good=0x20` at `before[after power_on]`, then `0xAF` with
   `0xFA` at `after [after power_on]` — the **same** `0xAF` write read back
   differently 10 ms apart.
2. `0x00` with `power_good=0x00` at `before[after program]` — a `0xAF` write
   **cleared** by the enable line's low→high edge.
3. `0x3F` with `power_good=0xFA` at `after [after program]`, and the same `0x3F`
   for `before frame` and `after settle` **without a further write**.
4. `int1=0x00 int2=0x00` at every one of those stages.
5. `0x3F` again after a full `power_on` (`0x20` → `0xAF`) and 540 ms.

Two models fail and one passes, and that is the test: storing the written byte and
returning it gives `0xAF` at step 3 (**wrong**); always returning `0x3F` gives
`0x3F` at step 1's first read (**wrong**); the model that reproduces both brackets,
the `0x00` between them and the stability after is the smallest this record
supports.

Cross-refs: `E-252`, `E-291`, `E-405`; `research/unknown-aspects-wave2/VCOM-RAIL.md` §3,
`TPS65185-REGS.md` §2.2-2.3, `VCOM-ORDER.md` §5.1, §8.
