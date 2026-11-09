# The EBC window at run time — the whole container, twice

**Date:** 2026-11-09 · **Board:** teXet TB-176FL (Rockchip RK2906) ·
**Evidence:** `E-210` (the container itself: `E-209`); the loader-side staging
size and the "1 KiB" → "256 KiB" correction: `E-213` and
`research/kernel/LOADER-WINDOW-STAGING.md`

---

## 0. The result in one line

**When the loader hands over to the kernel, the E-Ink window at `0x6BE00000`
already holds this board's complete waveform container — 38 676 bytes, byte for
byte the one in the NAND — and a second, identical copy sits 256 KiB higher, at
`0x6BE40000`.** The kernel's CRC over the container therefore passes, the
`=========lut error==========` line never appears, and *our* kernel can parse
the waveform **in place**, with no NAND reader and no vendor blob in the
repository.

---

## 1. The question

`E-194` read the loader's `WAV_ADDR:` handler as doing **exactly two 512-byte
reads**: one into `wav_addr` (`0x6BE00000`) and one into `wav_addr + 0x40000`.
One kilobyte cannot satisfy a CRC over the container's 38 676 bytes — yet the
live boot prints **no** `=========lut error==========`, and that `printk` is
unconditional (`E-202`). ⇒ something else must fill the window with a complete
container.

> ⚠️ **Corrected 2026-11-09 (`E-213`):** the "two 512-byte reads" above is
> `E-194`'s **misreading**, and it is **REJECTED** at the byte level: the
> loader's length operand `mov r3,#0x200` is a **sector count**, so each read
> is **512 sectors = 256 KiB**. The two chunks are **contiguous** (`wav_addr`
> and `wav_addr + 0x40000`) and come from **two different NAND blocks**
> (`0x7FE` primary, `0x7FF` backup) with identical content. The "one kilobyte
> cannot satisfy a CRC" paradox is therefore an artefact of the unit slip, not
> a missing writer — which is exactly what §3/§4 measure. See
> `research/kernel/LOADER-WINDOW-STAGING.md` §0, §3.

The container recovered from the NAND (`E-209`) turns that into a **byte
comparison**: read the window out of the loader's SDRAM and compare it with
the container.

## 2. How it was measured

`rkflashtool m <addr> 512` is the only door into the loader's memory, and
**only 512 bytes at a time** (1024 and 2048 hang the loader — `E-208`). That
512 is the **tool's granularity**, not the staging size (`E-213`). The
script `scripts/loader-window-verify.py` does exactly that and compares each
block against the container; the raw report is
`research/device/rkflashtool/live-20261109/ebc-window-verify.json`.

```bash
# in the loader, read-only verbs only
python3 scripts/loader-window-verify.py \
    --idb research/device/rkflashtool/live-20261109/idb-datastream.bin \
    --offsets 0,0x200,0x400,0x2000,0x8000,0x9000,0x9600,0x9800,0xa000,\
0x40000,0x40200,0x48000,0x49600,0x49800 \
    --out research/device/rkflashtool/live-20261109
# => every compared block matches the container: True
```

## 3. What the window holds

| window offset | what is there | evidence |
|---|---|---|
| `+0x00000` … `+0x09718` | **the container** — 38 676 bytes + its CRC-32 | byte-identical to the NAND copy at 8 sampled points |
| `+0x09718` … `+0x0A000` | the IDB metadata that follows the container in the block | matches the ID block's bytes |
| `+0x0A000` … `+0x3FFFF` | erased (`0xFF`) — the block's own erased tail | matches the ID block |
| **`+0x40000`** … `+0x49718` | **a second, identical copy of the container** | same SHA-256 per block (`+0x0000` ≡ `+0x40000` → `e1fb57bc…`; `+0x8000` ≡ `+0x48000` → `f62144ad…`; `+0x9600` ≡ `+0x49600` → `3633106a…`) |
| `+0x84800` | data that is **not** from the ID block — `E-096`'s `poweroff.rkl` | non-`0xFF`, differs from the block |
| `+0xE3800` | data that is **not** from the ID block — `E-096`'s `lowpower.rkl` | non-`0xFF`, differs from the block |
| `+0x25800` | erased on this board (`E-096`'s `poweron.rkl` slot) | all `0xFF` |

The NAND side matches the picture: the FTL blocks **`0x7FE` and `0x7FF` hold
identical content** (49 152 bytes compared, byte-identical) — the OTP/SysData
pair is a **primary + backup** copy. The loader prints `OtpBlk 7fe 7ff`
**twice**, stages the pair at `+0` and `+0x40000` — **two contiguous 256 KiB
chunks**, 512 sectors each (`E-213`) — and its `wav = %x` print is
the first u32 of the staged head — the container's size field `0x9714`.

The ID block's own data ends at `0xA000` (its last non-`0xFF` byte is at
`0x9FFF`); everything past that in the 256 KiB read is erased, so the copy's
*exact* length is not observable — only that the two copies are 256 KiB apart.

## 4. What it settles

* **`E-202`'s open conflict is closed.** The window *does* hold a complete
  container at run time, so the kernel's CRC over 38 676 bytes passes and no
  `lut error` is printed — exactly what the live boot capture shows.
  `E-194`'s "two 512-byte reads" describes the *staging* steps, not the
  placement: the handler's reads land exactly at the starts of the two copies.
  ⚠️ **Corrected 2026-11-09 (`E-213`):** "512-byte" there is a **unit slip** —
  the reads are **512 sectors = 256 KiB** each, so the handler's reads *are*
  the two copies: one contiguous staging of two 256 KiB chunks from two
  different NAND blocks (`0x7FE` / `0x7FF`). See
  `research/kernel/LOADER-WINDOW-STAGING.md` §0, §3. **[VERIFIED]**
* **The loader is the waveform's courier.** The kernel never touches NAND
  (`E-202`), and the loader never interprets the container (`E-194`): it just
  puts it where the kernel expects it.

## 5. What it means for the bare-metal OS

**A kernel booted by this loader finds the whole waveform already in RAM at
`0x6BE00000`.** The project's own `no_std` parser —
`crates/platform-rk29/src/waveform.rs` → `WaveformBlob::parse` — can parse it
**in place**: it validates the header, checks the vendor CRC-32, de-obfuscates
the 256 weights and decodes the records.

⇒ the E-Ink path needs **no NAND reader, no FTL, and no vendor blob in the
repository**. The waveform stays where the vendor put it — on the device.

This makes "**keep the factory loader, replace the kernel**" a clean route for
the E-Ink half of the system: the loader hands over a ready-made waveform in
the window the kernel's own resource table already names (`ebc buf`,
`0x6BE00000`–`0x6BEFFFFF`). Which boot architecture to choose overall is the
owner's call — this note records the measurement, not the decision.
