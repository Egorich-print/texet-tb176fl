# LOADER-CONTAINER-FIND — the board's own waveform container, located

**Date:** 2026-11-09 · **Board:** teXet TB-176FL (Rockchip RK2906) ·
**Method:** the loader's read-only verbs, measured live ·
**Evidence:** `E-208`

---

## 0. The result in one line

**The container header is in the loader's own SDRAM at `0x6BE00000` — the
very `WAV_ADDR` the parameter block names — and it is this board's own
container: size `0x9714` (9714 bytes), the magic `rkf:v1.0.108/16/13`, and
the vendor tag `Einks` at `+0x1C`.** It is a *different* container from the
RK2906 OEM reference packet the project has been carrying (`E-204`: that one
declares a 1024×758 `ED060XC5` panel; this board's is 800×600).

---

## 1. How it was found

The loader has four read-only verbs that can reach the NAND
(`scripts/loader-probe.py` runs the whole matrix and records what each one
returned — exit code, byte count, SHA-256, first bytes):

| verb | what it is | what it returned (2026-11-09) |
|---|---|---|
| `v` | chip version | `290X-2010.10.01-V100` |
| `n` | NAND info | Micron `2c 68 04 4a a9`, 4096 MB, block 1024 KB, page 4 KB, ECC 24, access 30 ns |
| `p` | the parameter block | 631 bytes — the device's own |
| `r <name>` | read a **partition** | works (`boot` → 16 MiB with `ANDROID!`, `misc` → zeros, `user` → streams) |
| `r <offset> <n>` | read **by offset** | works only inside the FTL's map — see §3 |
| **`i <offset> <n>`** | read **IDBlocks** | **the OTP block `0x7FE000` — the container's header** |
| **`m <offset> <n>`** | read the loader's **SDRAM** | **`0x6BE00000` — the container's header** |

The raw report is `research/device/rkflashtool/live-20261109/loader-probe-report.json`.

### 1.1 The header, byte for byte

`rkflashtool m 0x6be00000 512` returned 512 bytes whose first 32 are:

```
0000  14 97 00 00  d0 0a 00 00  72 6b 66 3a  76 31 2e 30   |.... ....rkf: v1.0
0010  2e 31 30 38  2f 31 36 2f  31 33 00 00  45 69 6e 6b   |.108 /16/ 13.. Eink
```

Decoded with the kernel's own layout (`crates/platform-rk29/src/waveform.rs`):

| offset | bytes | meaning |
|---|---|---|
| `+0x00` | `14 97 00 00` | **size field = `0x9714` = 9714** — the kernel's own limit is `0x40000` ✓ |
| `+0x04` | `d0 0a 00 00` | `0x0AD0` = 2768 |
| `+0x08` | `rkf:` | the file magic |
| `+0x0C` | `v1.0` | version |
| `+0x10` | `.108` | build |
| `+0x14` | `/16/` | version fields |
| `+0x18` | `13\0\0` | |
| `+0x1C` | `Eink…` | the **vendor tag `Einks`** ✓ |

**This is the container the kernel parses at runtime** — the same `rkf:v`
magic and the same `Einks` tag the project's own parser expects, and the
same size field `0x25F2 = 9714` the loader prints as **`wav = 9714`**
(`E-194`): the loader's `wav = %x` print is the first u32 of the bytes it
has just staged, and it is **this board's own** size.

---

## 2. Why the loader can read it and the kernel cannot

`E-202` established that the kernel never reads NAND: the container is
staged by the **loader**, which copies it to `WAV_ADDR` (`0x6BE00000`)
before jumping to the kernel. The loader does it in **two 512-byte reads**
(`E-194`) — one into `wav_addr`, one into `wav_addr + 0x40000` — from the
OTP/SysData block pair `0x7FE`/`0x7FF`.

That is exactly what the probe shows: the header is **in the loader's
SDRAM** at `0x6BE00000`, and the **ID-block read** (`i`) reaches the same
bytes at the NAND side, at sector `0x7FE000` — **byte `0xFFC00000`**, the
resolved offset of `E-203`. Three independent routes now agree on the same
place:

1. the loader's own address arithmetic (`block_id × unit`, `E-203`);
2. the loader's print (`OtpBlk 7fe 7ff`, `E-203`);
3. **the data itself** — the `i` read at sector `0x7FE000` returns the
   container's header.

---

## 3. The raw-offset read has a trap: it repeats the previous read

`rkflashtool r <offset> <n>` **does work** — but only inside the FTL's
logical map, and outside it, it returns **the bytes of the previous read**.

Measured, in order, on one healthy loader:

| command | bytes | what they are |
|---|---|---|
| `r 8192 32` | 16 KiB | the `misc` partition's zeros — byte-identical to `part-misc-head.bin` |
| `r 16384 32` | 16 KiB | the `kernel` partition's `0,1,2,3,…` pattern — byte-identical to `part-kernel-head.bin` |
| `r 8380416 32` | 16 KiB | **the same bytes as the line above** — not the OTP block |
| `r 8384512 32` | 16 KiB | the same again |

And the same command **first** on a freshly booted loader returns **0
bytes** — because there is no previous read to repeat.

⇒ the raw-offset path **cannot** deliver the OTP block; what looks like a
successful read of it is a stale buffer. The ways that really reach the
container are `i` (the ID-block path) and `m` (the loader's own SDRAM).

---

## 4. What is still missing

* The **full** 9714-byte container. The `m` read returns 512 bytes (the
  header); the `i` read returns the OTP block, from which the container
  must be cut.
* The **panel code** at `+0x2C` — the reference container's is
  `V220_C105_60_WN5E21_ED060XC5_CTC`; this one should name the board's
  **800×600 V220E** panel (`ED060SC7`/`SCE`/`SCF`/`SCG`, `E-204`). **That
  string is the single fact that would settle this board's panel identity**
  (`Q-003`).
* The **records** — the mode paths and the temperature bands — decoded with
  the repository's own codec (`tools/kernel-recover/decode_waveform.py`),
  and the **phase counts** for this panel, which is what the firmware
  actually needs (`VENDOR_PHASE_COUNTS` in
  `crates/platform-rk29/src/waveform.rs` is the *other* panel's).

## 5. The trap of this session

`rkflashtool m` accepts only a **512-byte** read: 1024 and 2048-byte reads
hung, and the loader then stopped answering until the book was power-cycled.
So the container must be pulled with `i` (or with repeated 512-byte `m`
reads), in **short** transfers, and never interrupted.
