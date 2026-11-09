# Where the waveform container is — and why we still do not have it

**Question.** The kernel parses the E-Ink LUT container out of RAM at
`0x6BE00000` (`E-190`). The loader seeds that window with **1 KiB** from the
NAND's OTP/SysData block pair (`E-194`). **Where is the container itself?**

**Answer, as far as the evidence goes: it is not in anything we hold.** A
rule-exact scan of **214 565 943 bytes** across **eleven** artefacts — including
the full 162 MB factory image — finds **zero** container candidates. Two of
the loader's nine possible `unit` values are **ruled out by data on disk**;
the other seven point into regions **we have never read**. The decisive next
step is cheap: **seven 512-byte reads** (§8).

> ⚠️ **Corrected 2026-11-09 (`E-213`):** the "**1 KiB**" in the question is
> **REJECTED** at the byte level — a **unit misreading** of the loader's own
> length operand. `mov r3,#0x200` is a **sector count**, so each of the two
> reads moves **512 sectors = 256 KiB**; the loader seeds the window with **two
> contiguous 256 KiB chunks** (`wav_addr` and `wav_addr + 0x40000`) read from
> **two different NAND blocks** (`0x7FE` primary, `0x7FF` backup — identical
> content). The container therefore *does* reach the window in full, and it was
> recovered from the NAND afterwards (`E-209`, `E-210`). Detailed derivation:
> `research/kernel/LOADER-WINDOW-STAGING.md` §0, §3. The "seven 512-byte
> reads" of the answer above are the **tool's** granularity (`rkflashtool r`
> of one 512-byte sector), not the staging size.

---

## 1. The reference container, verified byte for byte

`research/eink/artifacts/waveform-rk2906-oem.rkf` — 70 452 bytes (`0x11334`).

```text
0000  30 13 01 00 d0 0a 00 00 72 6b 66 3a 76 31 2e 30   |0.......rkf:v1.0|
0010  2e 31 30 38 2f 32 31 2f 31 32 00 00 45 69 6e 6b   |.108/21/12..Eink|
0020  73 00 00 00 ...                                     |s...........|
```

| field | offset | value |
|---|---|---|
| size, u32 LE | `+0x00` | `0x11330` (70 448) ≤ `0x40000` — **VERIFIED** |
| magic `rkf:v` | `+0x08` | `72 6b 66 3a 76` — **VERIFIED** |
| date string | `+0x13` | `"8/21/12"` — **VERIFIED** |
| vendor tag | `+0x1C` | `Einks` — **VERIFIED** |
| **panel code** | `+0x2C` | **`V220_C105_60_WN5E21_ED060XC5_CTC`** — **CORROBORATED** |
| header checksum | bytes **13, 15, 17** (decimal) | `100·0x31 + 10·0x30 + 0x31 = 5429` — **VERIFIED** |
| weights, raw | `+0x6D0` | `f6 ee 55 aa f5 51 aa 55 14 a8 55 aa aa 55 aa 55` — **VERIFIED** |
| weights, de-obfuscated (seeds `0xAA55AA55`/`0x55AA55AA`) | `+0x6D0` | `0x44a3, 0x45f, 0x241, 0x0, 0xa9, 0x327, 0x30, 0x0 …`, sum **138 096** — **VERIFIED** |
| CRC-32 | `+size` (`0x11330`) | stored LE `0xC907F383` — **VERIFIED** |

**The panel code is the first sighting of a panel identifier in the whole
project.** `V220_C105_60_WN5E21_ED060XC5_CTC` reads as a vendor part string —
`60` is consistent with the **6-inch** panel class and `ED060XC5` with an
**e-paper** display code. It is **not** the panel's *part number* as such,
but it is the closest thing to one that the firmware contains, and it sits in
the container the panel driver itself parses.

> ⚠️ **Index trap.** The checksum bytes are **decimal** 13/15/17 = hex
> `0x0D`/`0x0F`/`0x11`. Read as hex (`0x13`/`0x15`/`0x17`) the same container
> gives **6147**, not 5429. The *date string* is at hex `0x13` — the two
> collide.

## 2. The CRC is the vendor's, not a standard CRC-32

Over `b[0:0x11330]` the stored `0xC907F383` is reproduced by exactly one
variant:

| variant | value | matches |
|---|---|---|
| **vendor: poly `0x04C10DB7`, init 0, no final inversion, MSB-first** | **`0xC907F383`** | **YES** |
| zlib / ISO-HDLC | `0xEC6D3CA1` | no |
| reflected, init `FFFFFFFF`, no xorout | `0x6756E58F` | no |
| CRC-32/MPEG-2 (poly `0x04C11DB7`) | `0x311942C3` | no |
| CRC-32C (Castagnoli) | `0xE418A8EF` | no |
| CRC-32/BZIP2 | `0xCEE6BD3C` | no |

Note the polynomial: **`0x04C10DB7`**, not the standard `0x04C11DB7` — and it
is the kernel's own pool literal (`b7 0d c1 04`). The project's parser already
implements it (`crates/platform-rk29/src/waveform.rs`, `crc32_vendor`), so
**no code change is needed**; the point is recorded so that a future scan
does not "fix" the polynomial back to the standard one.

## 3. The scan — every file, every hit

Rule applied: `u32@+0 ∈ (0, 0x40000]` **and** `Einks`/`OED` at `+0x1C`, plus
an unrestricted search for both tags at any offset.

| file | bytes | tag anywhere | container candidates |
|---|---|---|---|
| `part-misc-head.bin` | 4 194 304 | 0 | **0** |
| `part-kernel-head.bin` | 8 388 608 | 0 | **0** |
| `part-boot-head.bin` | 8 388 608 | 1 @ `0x0049760C` | **0** |
| `part-recovery-head.bin` | 8 388 608 | 1 @ `0x0049760C` | **0** |
| `part-system-head.bin` | 8 388 608 | 0 | **0** |
| `part-user-head.bin` | 8 388 608 | 0 | **0** |
| `waveform-boot-4814320.bin` | 262 144 | 0 | **0** |
| `waveform-recovery-4814320.bin` | 262 144 | 0 | **0** |
| `parameter-block.bin` | 631 | 0 | **0** |
| `kernel-from-device.bin` | 5 339 176 | 1 @ `0x0049360C` | **0** |
| `teXet_TB-176FL_firmware_v1.0.img` | 162 494 052 | 7 | **0** |

Every tag hit is a false positive: `part-boot`/`part-recovery` at
`0x0049760C` and `kernel-from-device` at `0x0049360C` are the kernel's own
string **`COOKIE_ECHOED`**; the factory image's seven hits are byte
coincidences inside compressed data.

## 4. The two `waveform-*.bin` captures are blank NAND

* **byte-identical** to each other;
* 262 144 bytes of **100 % `0xFF`** — not a container, not a fragment, not a
  pointer table;
* the window is flash `0x497000 … 0x4D7000` = **`misc` + `0x97000`**, and the
  misc dump confirms an all-`0xFF` run there.

`hunt.log` records `'OED' at +4814348` while its own size-field line says
`0xffffffff` — the tag line is a stale accounting error. The real `OED` in the
boot partition sits **1528 bytes (`0x5F8`) away** from the logged offset, and
the misc partition has **no** tag hit at all. **The old hunt's hit lines are
not reproducible; the artefact it saved carries no waveform.**

## 5. The parameter block, and the real partition layout

`parameter-block.bin` is **631 bytes** (`0x277`), read at flash offset 0, and
is plain text with `key:value` pairs: `MAGIC: 0x5041524B`, `ATAG: 0x60000800`,
`KERNEL_IMG: 0x60408000`, **`WAV_ADDR:0x6be00000`**, `MACHINE: 2929`.

```text
mtdparts=rk29xnand:0x00002000@0x00002000(misc),0x00004000@0x00004000(kernel),0x00008000@0x00008000(boot),
0x00008000@0x00010000(recovery),0x00078000@0x00018000(backup),0x0003a000@0x00090000(cache),
0x00100000@0x000ca000(userdata),0x00002000@0x001ca000(kpanic),0x00080000@0x001cc000(system),-@0x0024c000(user)
```

| # | partition | byte offset | size | ends at |
|---|---|---|---|---|
| — | *loader/IDB area, no MTD* | `0x00000000` | 4 MiB | `0x00400000` |
| 0 | `misc` | `0x00400000` | 4 MiB | `0x00800000` |
| 1 | `kernel` | `0x00800000` | 8 MiB | `0x01000000` |
| 2 | `boot` | `0x01000000` | 16 MiB | `0x02000000` |
| 3 | `recovery` | `0x02000000` | 16 MiB | `0x03000000` |
| 4 | `backup` | `0x03000000` | 240 MiB | `0x12000000` |
| 5 | `cache` | `0x12000000` | 116 MiB | `0x19400000` |
| 6 | `userdata` | `0x19400000` | 512 MiB | `0x39400000` |
| 7 | `kpanic` | `0x39400000` | 4 MiB | `0x39800000` |
| 8 | `system` | `0x39800000` | 256 MiB | `0x49800000` |
| 9 | `user` | `0x49800000` | **2628 MiB** | `0x0EDC00000` |

The sizes × 512 reproduce the live `/proc/mtd` sizes **exactly** (ten
partitions = 3800 MiB), which confirms the cmdline numbers are **512-byte
sectors**. The chip's remaining **292 MiB** lies outside the MTD layout.

Dump base offsets were verified **from content**, not assumed: `boot` and
`recovery` carry the `ANDROID!` header (`kernel_addr=0x60408000`, image at
file `0x4000`), `system` is an ext3 volume named `system`, and `user` is a
**FAT32** volume labelled `TB-176FL` whose BPB `total_sectors_32 = 5 382 144`
= 2628 MiB = the `user` partition size exactly.

## 6. Geometry — the sources disagree

| source | page | block | ECC | access time |
|---|---|---|---|---|
| the **USB loader's own table** (`research/device/rkflashtool/nand-info.txt`) | **4 KB** | **1024 KB** | 24 | 30 |
| the **kernel**, live (`E-187`) | — | — | **18** | **32 ns** |
| the Micron MT29F32G08 datasheet (quoted in `research/rk29-reference/NAND-STORAGE.md`) | 2 KB | 128 KB | 18 | 32 ns |

The datasheet figure is **not corroborated by any artefact from this board**:
the loader's table says 4 KB / 1 MiB. The kernel's
`totalLogicBlkRaw 1902` reconciles with the MTD span as `1902 × 2 MiB =
3804 MiB` (the FTL's own unit is `INFERRED`, not measured). **The absolute
container offset does not depend on any of this** — it depends on the
loader's `unit` (§7), which is a runtime value.

## 7. Where the container must be

> **✅ Resolved 2026-11-08 (`E-203`).** `unit` is the **FTL block stride in
> 512-byte sectors**, and it is **4096 sectors = 2 MiB (0x200000 bytes)**.
> Three independent routes agree — the loader's own 20-block OTP scan window
> (`OtpBlk 7fe/7ff` ⇒ 2048 FTL blocks), the capacity arithmetic, and the
> kernel's live `totalLogicBlkRaw 1902 × 2 MiB = 3804 MiB` matching the MTD
> span exactly. **The two reads therefore land at `0xFFC00000` and
> `0xFFE00000` — the last 4 MiB of the 4 GiB chip**, outside the MTD layout
> and never read by any dump we hold.
>
> A new caveat: the loader *finds* those blocks by scanning for a first u16
> of **`0xFAxx`** — the Rockchip **FTL "system area" / ID-Block** marker — so
> the pair may be **IDB metadata** rather than the waveform. The
> discriminator is the tag at `+0x1C`.

The loader's *only* use of `WAV_ADDR` is two 512-byte reads at
**`block_id × unit`**, `block_id ∈ {0x7FE, 0x7FF}` (`E-194`, `VERIFIED` at
instruction level). The live loader prints the first word of the first read
as **`wav = 9714` = `0x9714`** (hex — 38 676 bytes) — and `0x9714 ≤ 0x40000` is exactly a container
**size field** at `+0`. ⇒ **the container's header sits at NAND offset
`0x7FE × unit`** (`INFERRED`).

⚠️ **Corrected 2026-11-09 (`E-213`):** "two 512-byte reads" is a **unit
misreading** — the operand is a **sector count**, so each read is **512
sectors = 256 KiB**; the two chunks are **contiguous** (`wav_addr` and
`wav_addr + 0x40000`) and come from **two different NAND blocks** (`0x7FE`
primary, `0x7FF` backup) with identical content. The container's **whole**
body therefore reaches the window, at `+0` and again at `+0x40000` (measured,
`E-210`). See `research/kernel/LOADER-WINDOW-STAGING.md` §0, §3.

| `unit` | header offset | sector | lands in | held? | state |
|---|---|---|---|---|---|
| `0x200` (512 B) | `0x000FFC00` | `0x7FE` | loader/IDB area | no | excluded by `E-203` |
| `0x800` (2 KiB) | `0x003FF000` | `0x1FF8` | loader/IDB area | no | excluded by `E-203` |
| `0x1000` (4 KiB) | `0x007FE000` | `0x3FF0` | **misc** | yes | **RULED OUT** |
| `0x2000` (8 KiB) | `0x00FFC000` | `0x7FE0` | **kernel** | yes | **RULED OUT** |
| `0x4000` (16 KiB) | `0x01FF8000` | `0xFFC0` | **boot** (2nd half) | no | excluded by `E-203` |
| `0x10000` (64 KiB) | `0x07FE0000` | `0x3FF00` | **backup** | no | excluded by `E-203` |
| `0x40000` (256 KiB) | `0x1FF80000` | `0xFFC00` | **userdata** | no | excluded by `E-203` |
| `0x100000` (1 MiB) | `0x7FE00000` | `0x3FF000` | **user** | no | excluded by `E-203` |
| **`0x200000` (2 MiB)** | **`0xFFC00000`** | **`0x7FE000`** | **chip tail** | **no** | **← THE ONE (`E-203`)** |

The two ruled-out rows are erased NAND on disk:

```text
part-misc-head.bin   +0x3fe000 : ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff
part-kernel-head.bin +0x7fc000 : ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff
```

**Coverage: 44.0 MiB + 631 B = 1.07 % of the 4096 MiB chip.** Not covered:
the loader/IDB area `0x00000277–0x00400000` (4 MiB, **never read at all**),
the second half of `boot` and `recovery`, `backup` (240 MiB), `cache`
(116 MiB), `userdata` (512 MiB), `kpanic`, most of `system` (248 MiB), most
of `user` (2620 MiB) and the chip tail (292 MiB).

> ⚠️ **The bound on this whole inference.** The loader copies only **1 KiB**
> into the 1 MiB window at `0x6BE00000`, and the kernel's
> `epd_lut_from_nand_init` **does not read the flash itself**. So even a
> positive hit on the header would leave the *body* — the weights at `+0x6D0`
> and the CRC at `+size` — unexplained: **the mechanism that fills the rest
> of the window is still open** (`E-190`, `E-194`).
>
> ⚠️ **Corrected 2026-11-09 (`E-213`):** this bound no longer binds — the
> "**1 KiB**" is a **unit misreading** (`mov r3,#0x200` is a **sector count**,
> so each read is **512 sectors = 256 KiB**), and the two reads are
> **contiguous** and come from **two different NAND blocks** (`0x7FE` /
> `0x7FF`). The **whole container** is staged — body and CRC included — and
> was measured at run time (`E-210`); the "mechanism that fills the rest of
> the window" is the loader's `WAV_ADDR:` handler itself. The bound above is
> kept as it was written. See `research/kernel/LOADER-WINDOW-STAGING.md` §0, §3.

## 8. The next read (read-only, no destructive verbs)

In **LOADER/MASKROM** mode with `rkflashtool v6.1`. Every command below is
`r` (read) — the verbs `w j P e M B b` stay forbidden.

**Step 1 — seven one-sector probes (3.5 KiB of traffic).** Check the first
u32 for `0x000025F2` and `+0x1C` for `Einks`/`OED`. With `unit` resolved
(`E-203`), the **first two are the ones that matter** — the rest are
fallbacks that cost 512 bytes each:

```bash
rkflashtool r 8380160 1 > /tmp/probe-u2m.bin      # sector 0x7FE000 -> byte 0xFFC00000  <- THE ONE
rkflashtool r 8384512 1 > /tmp/probe-u2m-b.bin    # sector 0x7FF000 -> byte 0xFFE00000  <- the 2nd read
rkflashtool r 4194304 1 > /tmp/probe-u1m.bin      # sector 0x3FF000 -> byte 0x7FE00000
rkflashtool r 1048320 1 > /tmp/probe-u256k.bin    # sector 0x0FFC00 -> byte 0x1FF80000
rkflashtool r  261888 1 > /tmp/probe-u64k.bin     # sector 0x03FF00 -> byte 0x07FE0000
rkflashtool r   65472 1 > /tmp/probe-u16k.bin     # sector 0x00FFC0 -> byte 0x01FF8000
rkflashtool r    8184 1 > /tmp/probe-u2k.bin      # sector 0x001FF8 -> byte 0x003FF000
rkflashtool r    2046 1 > /tmp/probe-u512.bin     # sector 0x0007FE -> byte 0x000FFC00
```

**Step 1b — the 4 MiB chip tail** (subsumes every probe above, and is the
region the kernel cannot see):

```bash
rkflashtool r 8380160 8448 > /tmp/chip-tail.bin    # sectors 0x7FE000..0x810000 = the chip's last 4 MiB
```

**Step 2 — the loader/IDB area (4 MiB, never read).**
`rkflashtool r 0 8192 > /tmp/loader-area.bin` (sectors `0x0–0x1FFF`) — this
holds the Rockchip IDB/SysData pair and the parameter block, and covers the
two smallest `unit` hypotheses.

**Step 3 — the second half of `boot`** (the `unit = 16 KiB` candidate):
`rkflashtool r 98304 8192 > /tmp/boot-tail.bin` (sectors `0x18000–0x1FFFF`).

**Step 4 — only if 1–3 are negative:** `backup`, `userdata`, `user`, chunked.
The `system` read stalled once on this board, so chunk every read **and keep
the chunks** — the earlier hunt did not, which is why it holds nothing.

If a probe returns `f2 25 00 00` as its first u32, the container's header is
located and `unit` is pinned; then read ±64 KiB around it to capture the full
9 714-byte container with its CRC.
