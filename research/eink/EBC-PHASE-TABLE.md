# The phase table the panel gets — and the zeros we were giving it (2026-11-10)

## 1. The finding

The driver stages a **phase table** into the EBC controller's own DSP aperture
(the 4 KiB window at the controller base `0x10114000` + `0x1000`) and then
tells the controller how many 64-byte chunks are there. **The bytes we stage
for the mode the board actually drives were all zeros.** The factory stages
the panel's real table for the same mode.

The cause is not a small offset: our decoder implements **one** of the
factory's **six** record formats — and applies it to every mode.

| | what the factory does | what we do |
|---|---|---|
| mode 2 (`EPD_FULL_GC16`), 22 °C | decode **640 bytes** (`phases × 64`) straight out of the compressed record | decode **3 bytes** (`(phases + 3) / 4`), then expand the RST form → **640 zeros** |
| result in the aperture | 640 bytes, 18 of them non-zero (sha256 `f76e0e67…`) | 640 zero bytes |

`expand_rst` is the factory's `rst_format_change` — and it is only on **one**
of the factory's six paths. `E-119` proved that our `expand_rst` and the
factory's `rst_format_change` are the same function; it never proved that
the factory *calls* it on the path we drive. It does not.

## 2. The factory's six record formats

`epd_lut_data_get` (`0xC05A0840`, file `0x198840`) selects one of **six**
blocks by a runtime slot: `sub r6, r6, #1` (`0x1988B0`) and
`ldrls pc, [pc, r6, lsl #2]` (`0x1988D0`), with the table at file `0x1988D8`:

| slot | block (VA) | path | the decode |
|---|---|---|---|
| 1 | `0xC05A08F0` | `Mode1` (temp table at blob `+0x91`) | `zip_decode` → `(phases + 3) / 4` bytes (`add r7, r6, #3` + `asr r7, r7, #2` @ `0xC05A0964`), then **`rst_format_change`** (`0xC05A06E0`) expands them to `phases × 64` |
| 2 | `0xC05A09D0` | `Mode2` (`+0xD1`) | `zip_decode` → **`phases × 64`** directly (`lsl r6, r6, #6` at `0xC05A0A50`) |
| 3 | `0xC05A0A58` | `Mode3` (`+0x151`) | **`phases × 64`** directly — the block jumps into slot 6's decode tail (`b #0xC05A0DD0`) |
| 4 | `0xC05A0AD8` | `Mode4` (`+0x191`) | `zip_decode` → **`phases × 8`** bytes (`lsl r7, r6, #3` @ `0xC05A0B4C`), then **`gray2_data_change`** (`0xC05A0768`) expands them to `phases × 64` |
| 5 | `0xC05A0BA0` | **two** tables: `Mode2` (`+0xD1`) and `Mode4` (`+0x191`) | `zip_decode` → **`phases × 64`** directly (`lsl r6, r6, #6` at `0xC05A0C20`), and then the **`0x191` record is walked again** (`0xC05A0C74`), decoded as **`phases × 8`** (`0xC05A0CE4`) and **merged** into the first table's words (`0xC05A0CF8`–`0xC05A0D44`) |
| 6 | `0xC05A0D54` | `Default` (`+0x111`, word base `+0xF4`) | **`phases × 64`** directly (`lsl r6, r6, #6` at `0xC05A0DD8`) |

**Slot 5's merge** replaces the **bottom pair** (bits 0-1) and the **top pair**
(bits 30-31) of every u32 of the first table with the second record's codes;
bits 2-29 survive (`bic r8, r8, #0xc0000003` + two `orr`s). It is **not** a
no-op: on this board's container it changes 1340 bytes of mode 0's band-0
table (of 7616), 532 of band 7 (of 3456) and 321 of band 12 (of 4352). Only
mode 0 (`EPD_AUTO`) dispatches to slot 5.

**Two zero-phase fallbacks** the model deliberately does **not** follow: a
record that declares **zero** phases sends the driver to another slot's
block — slot 3 → slot 2 (`beq #0xC05A09D0` @ `0xC05A0AD0`) and slot 6 →
slot 4 (`beq #0xC05A0AD8` @ `0xC05A0DCC`). This board's `0x151` (Mode3)
table declares zero phases throughout, so the factory would serve mode 10
the `0xD1` records. Our model reports **no waveform** instead, so the driver
**refuses** the update rather than driving another mode's table.

**The slot comes from the mode**, through the thirteen-entry dispatch table at
file `0x19A1E4` (`ebc_register_update`, `0xC05A2130`), whose per-mode blocks
load the slot into `r1`:

| mode | block | slot | | mode | block | slot |
|---:|---|---:|---|---|---|---:|
| 0 | `0xC05A2228` | 5 | | 7 | `0xC05A2260` | 2 |
| 1 | `0xC05A2260` | 2 | | 8 | `0xC05A2260` | 2 |
| 2 | `0xC05A2238` | **6** | | 9 | `0xC05A2260` | 2 |
| 3 | `0xC05A2260` | 2 | | 10 | `0xC05A2240` | 3 |
| 4 | `0xC05A2260` | 2 | | 11 | `0xC05A2260` | 2 |
| 5 | `0xC05A2218` | **1** | | 12 | `0xC05A2238` | **6** |
| 6 | `0xC05A2250` | 4 | | | | |

⇒ **only mode 5 uses the RST form.** Modes 2 and 12 — the board's refresh
modes — use slot 6 and decode the table directly.

Our `ModePath::for_mode_id` (`crates/platform-rk29/src/waveform.rs`) already
picks the same **path** per mode ✓; what was wrong is the **format**: the
decode length and the expansion were fixed to slot 1's rule for every mode.

## 3. How the table reaches the controller

`epd_lut_data_get` stores the table's base pointer at `ebc_info + 0x13C`
(slot 6: `str r0, [r4, #4]` at `0x198DFC`), and `ebc_register_update` calls
the LUT op with `r0 = ebc_info + 0x138` (`0x19A1D0`) — which closes the
`INFERRED` link in `research/unknown-aspects-wave2/EBC-DSP-0x1000.md` §7.
The phase count is the byte the driver reads with `ldrb` and stores at
`ebc_info + 0x138` (slot 6: `str r6, [r4]` at `0x198DC8`); the EBC's frame
path then copies `count × 64` bytes from that table into the aperture.

## 4. How this was verified — twice, independently

**A. The factory's own code, emulated.** The factory's `epd_lut_analying`
and `zip_decode` run under Unicorn on this board's real container; the
mode-2 / 22 °C table comes out as **640 bytes, sha256
`f76e0e6722abba36ae57209a018378a4eb4fa76ad2d52081a35c6dbdb19e3a1b`**, with
byte 3 = `0x80` and byte 60 = `0x01` in phases 0–8 and phase 9 all zero.

**B. The project's own decoder, with the factory's length.** The record at
file offset `0x9030` of `research/eink/artifacts/waveform-tb176fl-board.rkf`
(path `Default`, band 7 = 22 °C) declares **10 phases** and carries a
248-byte compressed stream. Decoding it with the project's Huffman decoder
(`tools/kernel-recover/zip_ref.py`):

```
our rule   (phases + 3) / 4 =    3 B  -> 0 non-zero bytes
factory    phases * 64       =  640 B  -> 18 non-zero bytes
             sha256 f76e0e6722abba36ae57209a018378a4eb4fa76ad2d52081a35c6dbdb19e3a1b
```

— the same digest the factory's own code produces. Two independent methods,
one byte-identical result.

**C. Every record of the board's own container, under its own slot's rule.**
All 13 modes × 13 temperature bands: **zero failures**. The rule that fits
mode 2 is not the rule that fits mode 5, and the container proves it — the
same record decoded under the two rules gives two different tables, one of
them all zeros.

## 5. What follows from it

* The panel cannot move with zeros in the aperture: the DSP has no phase
  table to scan the frame with. **This is a defect of the same class as the
  frame's ending words (`E-269`) and the acknowledge (`E-270`), and it is
  independent of them** — all three had to be fixed.
* The mode→slot→format model is the missing piece in our decoder: one
  global rule cannot serve six formats.
* The Python research tool `tools/kernel-recover/decode_waveform.py`
  carried the same single rule in its docstring and in its code; it now
  carries the slot model too (§6).
* `crates/platform-rk29/src/dspram.rs` and `E-119` claimed that the bytes
  this module stages are the factory's bytes. That is true **only for
  mode 5** — the claim is now scoped to the slot that earns it (§6).
* The vendor containers are third-party binaries and are **not committed**;
  the regression test must therefore pin a fixture (the project's existing
  practice — `crates/platform-rk29/src/lutcodec_vectors.rs` embeds
  vendor-derived vectors as hex) and not require the blob.

## 6. What was done (2026-11-10)

The model is now in the code, and the fixture is pinned.

### The driver

`crates/platform-rk29/src/waveform.rs` gained the slot model:

* `LutSlot` — the six slots, with `for_mode_id()` (the dispatch table of
  §2), `temp_base()`, `decode_len()`, `expansion()` and
  `secondary_temp_base()`;
* `LutExpansion` — `None` / `Rst` / `Gray2`;
* `expand_gray2()` — the port of `gray2_data_change` (`0xC05A0768`):
  the intermediate is **8 bytes per phase** (two u32 words), and the
  factory writes **16 u32 words per phase**:

  ```text
  w0 = intermediate[phase * 8 .. phase * 8 + 4]      (little endian)
  w1 = intermediate[phase * 8 + 4 .. phase * 8 + 8]
  word[lane] = ((w0 >> (2 * lane)) & 3) | (((w1 >> (2 * lane)) & 3) << 30)
  ```

  — `asr r8, r6, r3` + `and r8, r8, #3` take the field of `w0`, `asr sl,
  r5, r3` + `orr r8, r8, sl, lsl #30` put the field of `w1` into the top
  pair of the same word;
* `merge_gray2()` — slot 5's **second stage**: the `0x191` record is read
  and decoded as `phases * 8` bytes, and its codes **replace** the bottom
  and top pairs of every u32 of the table the `0xD1` record produced
  (`bic r8, r8, #0xc0000003` + two `orr`s; bits 2-29 survive).

`WaveformBlob::parse` now asks the slot for the decode length and the
expansion instead of applying slot 1's rule to every mode. `RecordRef`'s
`decoded_len()` takes the slot as an argument, so a call that forgets it
does not compile.

### The fixture

`crates/platform-rk29/src/waveform_vectors.rs` pins the board's own
mode-2 record — the 256 de-obfuscated weights, the 248-byte compressed
stream of the record at file offset `0x9030`, and the **640-byte table** the
factory produces out of it (18 non-zero bytes, sha256 `f76e0e67…`). It is
generated by `tools/kernel-recover/make_phase_fixture.py`, which refuses to
write a fixture that is not the factory's table.

Two tests guard it:

* `the_board_record_decodes_into_the_factorys_table` — the slot-6 rule
  reproduces the 640 bytes exactly;
* `the_old_rule_would_have_staged_zeros` — slot 1's rule on the very same
  record gives three bytes and an **all-zero** table. This is the defect,
  pinned so it cannot come back.

### The research tool

`tools/kernel-recover/decode_waveform.py` walks the six slots, decodes
with each slot's length and expands with each slot's expansion — and it
carries slot 5's second stage too, so the tool and the driver agree.

### The two cross-checks

* mode 2, band 7 (22 °C): 640 bytes, 18 non-zero, sha256
  `f76e0e6722abba36ae57209a018378a4eb4fa76ad2d52081a35c6dbdb19e3a1b` —
  the Rust decoder, the Python tool and the factory's own emulated code
  all produce it.
* mode 0, band 7 (22 °C), the merged slot-5 table: 3456 bytes, sha256
  `56a9add660ca16e8c74c99223ca3a12844f567f04c68727b4083dddc0f2ef0ea` —
  the Rust `merge_gray2` and a standalone Python reference produce it
  byte for byte.

### What was *not* done

The **fifth** image does not contain any of this: it is the VCOM probe, and
the panel drive is not in it. The fix arrives with the **sixth** image —
the one that actually drives the glass.

The two **zero-phase fallbacks** (§2) are deliberately not followed: a
record that declares no phases means **no waveform** here, so the driver
refuses the update instead of driving another mode's table.

**Still `UNKNOWN`:** what the DSP *means* the bytes; whether either table
moves the panel; the interior of the aperture's other three quarters. And
whether the glass moves is still `BLOCKED_HARDWARE` — no amount of reading
replaces the board.
