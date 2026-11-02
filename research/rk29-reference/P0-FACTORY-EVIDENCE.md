# P0 — Factory Evidence for the Hardware Identity

**Date:** 2026-10-30 · **Status:** `VERIFIED` where marked · **Method:** static analysis of the factory firmware image

This note records what the **factory image itself** says about the hardware,
as a direct answer to the two questions raised during the review of the first
autonomous pass:

1. Does `MACHINE: 2929` identify **RK2918** specifically, or only the RK29xx family?
2. The **128 MiB** RAM figure contradicts `WAV_ADDR = 0x6be00000` — which is right?

Both questions have the same root cause: **the first pass read only one of the
two independent configuration blocks in the image.** There are two, they
disagree, and the second one had been missed.

---

## 1. The image contains two configuration documents, not one

| Document | Where | Format | What it states about the machine |
|---|---|---|---|
| `PARMw` parameter block | file offset `0x57640` | text `KEY:VALUE` lines | `MACHINE_MODEL: rk29sdk`, `MACHINE_ID: 007`, `MANUFACTURER: RK29SDK`, `MACHINE: 2929`, `ATAG`, `KERNEL_IMG`, `WAV_ADDR`, and the kernel command line |
| **`RKAF` package descriptor** | file offset **`0x2ae40`** | binary header + text sections | `rk29sdk` / `007` / `RK29SDK` in the header, and a full `MACHINE_INFO` / `RAM` / `PARTITIONS` specification |

The `RKAF` block was found by searching the image for the chip-name strings
(`rk29`, `RK29`) — it is not adjacent to the parameter block and is not
referenced by it.

### 1.1 The `RKAF` header (`0x2ae40`)

```
+0x00  52 4b 41 46          "RKAF"
+0x04  00 c8 ac 09          u32 (checksum or size — not decoded)
+0x08  "rk29sdk"            machine model   (NUL-terminated, padded)
+0x28  "007"                machine id      (NUL-terminated, padded)
+0x48  "RK29SDK"            manufacturer    (NUL-terminated, padded)
```

### 1.2 The `RKAF` text sections

```
BEGIN MACHINE_INFO
    magic=0x5041524B
    manufacturer=rock-chips
    machine_model=rk2818sdk
    machine_id=1616
END

BEGIN RAM
    base_addr=0x60000000
    size=128
    atag_addr=0x60000800
    krnl_addr=0x60008000
END

BEGIN PARTITIONS
    mtd_id=rk28xxnand
    parameter 0x00000000:0x00002000:fh
    misc      0x00002000:0x00002000:f
    kernel    0x00004000:0x00004000:f
    boot      0x00008000:0x00002000:f
    recovery  0x0000A000:0x00004000:f
    system    0x0000E000:0x00038000:f
    backup    0x00046000:0x0003A000:
    cache     0x00080000:0x0003A000:
    userdata  0x000BA000:0x00080000:
    user      0x0013A000:0xFFFFFFFF:
END
```

The package also names its bootloader:

```
../tools/RK29xxLoader(L)_V2.37.bin
```

### 1.3 Reproducibility

`tools/firmware-extract/extract_firmware.py` now parses this block and emits
`research/factory-firmware/extracted/RKAF.json`. Re-running the extractor
reproduces every value above; nothing here rests on a one-off reading.

```
$ python3 tools/firmware-extract/extract_firmware.py <image> research/factory-firmware/extracted
rkaf descriptor    : [{'value': 'rk29sdk'}, {'value': '007'}, {'value': 'RK29SDK'}, ...]
rkaf machine_info  : {'magic': '0x5041524B', 'manufacturer': 'rock-chips',
                      'machine_model': 'rk2818sdk', 'machine_id': '1616'}
rkaf ram           : {'base_addr': '0x60000000', 'atag_addr': '0x60000800',
                      'krnl_addr': '0x60008000', 'size_mb': 128}
rkaf mtd_id        : rk28xxnand  loader=../tools/RK29xxLoader(L)_V2.37.bin
```

---

## 2. Question 1 — how specifically can the SoC be named?

### What the evidence actually says

| Signal | Value | Says |
|---|---|---|
| `PARMw` `MACHINE_MODEL` | `rk29sdk` | the **SDK/board family** is the RK29 generation |
| `PARMw` `MACHINE` | `2929` | a machine id within that SDK |
| `RKAF` header | `rk29sdk` / `007` / `RK29SDK` | same statement, independently |
| `RKAF` `MACHINE_INFO` | **`rk2818sdk`** / `1616` | the **SDK template** shipped in the package is the RK28xx one |
| loader binary | `RK29xxLoader(L)_V2.37.bin` | the bootloader is the **RK29xx** loader |
| `mtd_id` | **`rk28xxnand`** (RKAF) vs **`rk29xxnand`** (cmdline) | two different driver-family names |

### Verdict

**The image identifies the RK29xx generation and the `rk29sdk` board model
(`VERIFIED`). It does not, on its own, prove that the silicon is an RK2918
rather than another RK29xx part.**

The first pass wrote "RK2918" with `CORROBORATED` confidence and the report
said "RK2918 confirmed". That was too strong: `MACHINE: 2929` is a *machine
id*, and the package's own reference template says `rk2818sdk` — which is
exactly the kind of ambiguity the review flagged.

What can be said without external sources:

* The device runs a Rockchip **RK29xx-generation** bootloader and SDK. `VERIFIED`.
* The board model is `rk29sdk`. `VERIFIED`.
* The physical part is most likely **RK2918**. `INFERRED` — pending the
  hardware chip id from the device, or an authoritative chip-code table.

**Note on the RK2818 lineage.** RK2818 and RK2918 are the same generation of
Rockchip silicon under two names (the RK28xx loader was carried forward as
"RK29xx Loader"), which would explain why one package names both. This
plausibility is *not* a substitute for a chip id, and it is **not** treated as
proof here. `research/rk29-reference/RK29-CHIP-IDENTIFICATION.md` records
the authoritative chip-code mapping and the final verdict.

### The loader header's own chip field — the decisive answer

The `BOOTf` loader header has a chip field, and the Rockchip tooling defines
its value. The struct is `STRUCT_RKBOOT_HEAD` + `STRUCT_RKTIME` in
rockchip-linux/rkdeveloptool (`RKBoot.h`, `DefineHeader.h`):

```
uiTag          = "BOOT"
usSize         = 0x0066
dwVersion      = 0x237
dwMergeVersion = 0x01030000
stReleaseTime  = 2013-03-08 17:18:55
emSupportChip  = 0x50        <-- at byte +21 of the header
```

`0x50` is `RK29_DEVICE` in `ENUM_RKDEVICE_TYPE`:

| Value | Family |
|---|---|
| `0x10` | RK27 |
| `0x20` | RK28 |
| **`0x50`** | **RK29xx** (RK2908 / RK2918 / RK2928 / RK2929) |
| `0x60` | RK30xx |
| `0x70` | RK31xx |
| `0x80` | RK32xx |

**There is no sub-chip selector in the header.** The loader therefore
identifies the device as *RK29-family, generically*. This confirms the
review's reading and settles the question: the image cannot name RK2918
specifically, and the first pass's "RK2918 confirmed" was wrong.

(Incidentally, the `37 50` byte pair in the header is a coincidence:
`0x37` is the release-time *seconds* field and `0x50` is `emSupportChip`.)

### What would settle it

1. The **hardware chip id** read from the device (`/proc/cpuinfo` or the
   Rockchip id register).
2. The chip-type code carried in the `BOOTf` loader header, once the field
   layout is confirmed against `rkdeveloptool`/`rkbin` — the bytes at `0x66`
   are dumped in the extractor for this purpose.
3. A chip-code table entry for the value in that header.

---

> ⚠️ **Superseded 2026-10-31 (MISSION-002):** the 128 MiB figure is the RKAF *SDK template's* value, not this board's DRAM. The board's DRAM must cover `0x6BF00000` (≥ 192 MiB, likely a 256 MiB part), and `WAV_ADDR 0x6BE00000` is the EBC waveform buffer. See `research/rk29-reference/RK2918-MEMORY-MAP.md` and `research/EVIDENCE-INDEX.md` (`E-029b`, `E-024`).

## 3. Question 2 — RAM size and the `WAV_ADDR` contradiction

### RAM: 128 MiB is `VERIFIED`, and it is right

`RKAF` `BEGIN RAM` states `base_addr=0x60000000` and **`size=128`** — the
DRAM size in megabytes, in the same block that states the base address. The
first pass had 128 MiB as merely `CORROBORATED`; it is now `VERIFIED` from the
image itself.

The DRAM window for a 128 MiB part at base `0x60000000` is:

```
0x60000000 .. 0x68000000      (128 MiB)
```

### `WAV_ADDR = 0x6be00000` is **outside** that window

```
0x6be00000 - 0x60000000 = 0xBE00000 = 199 229 440 bytes = 190 MiB
```

190 MiB into a 128 MiB DRAM is 62 MiB past the end. **The review's arithmetic
is correct**, and the first pass listed `WAV_ADDR` without this caveat — that
was an omission.

### So `WAV_ADDR` is not a DRAM address on this configuration

The available readings, in order of likelihood:

1. **It is a stale field.** The parameter block is produced by the SDK build
   and copied between board configurations; `WAV_ADDR` is a *waveform/LUT
   load address* template value that this board never uses.
2. **It names an address in a different memory space.** Rockchip parts map
   flash (and sometimes a dedicated EPD buffer/SRAM) into a CPU-visible
   window outside DRAM. `0x6be00000` could be in such a window.
3. **It is only meaningful with a larger DRAM**, i.e. the parameter block
   came from a board with more RAM than this one has.

The factory image does **not** contain enough information to choose between
these. What it does contain is decisive evidence for the *conflict* itself,
which is recorded in the evidence index.

**This does not invalidate the parameter block.** `ATAG = 0x60000800` appears
in *both* documents and agrees, and `base_addr = 0x60000000` agrees too, so
the block is demonstrably about this machine. One field in it does not fit.

### The kernel address also differs between the two documents

| Field | `PARMw` | `RKAF` | Agree? |
|---|---|---|---|
| ATAG | `0x60000800` | `0x60000800` | ✅ |
| DRAM base | (`0x60000000` implied) | `0x60000000` | ✅ |
| Kernel | `KERNEL_IMG = 0x60408000` | `krnl_addr = 0x60008000` | ❌ |
| RAM size | — | `128` | — |
| Storage driver | `rk29xxnand` | `rk28xxnand` | ❌ |

`0x60008000` is 32 KiB into DRAM — immediately after the ATAG block, which is
where an early-boot loader would place the kernel. `0x60408000` is 4 MiB in.
Both are plausible for different boot stages; the image alone does not say
which stage `KERNEL_IMG` describes.

---

## 4. Consequence: the physical storage type is `UNKNOWN`

The first pass said "NAND flash" as `VERIFIED`, on the strength of the
string `rk29xxnand`. The image contains **`rk29xxnand` *and* `rk28xxnand`**,
in two documents describing two different partition tables.

`mtd_id` / `mtdparts` names Rockchip's **driver family**, not the physical
part. So:

* The storage is behind an MTD/NAND-style driver. `VERIFIED`.
* The **physical** NAND part, its geometry and its capacity. `UNKNOWN`.
* Whether the two partition tables describe the same flash layout. `UNKNOWN`.

---

## 5. Which partition table is the device's?

Both tables are in the image:

| # | `RKAF` template (`rk28xxnand`) | `PARMw` cmdline (`rk29xxnand`) |
|---|---|---|
| 0 | `parameter` `0x0:0x2000` | `misc` `0x2000:0x2000` |
| 1 | `misc` `0x2000:0x2000` | `kernel` `0x4000:0x4000` |
| 2 | `kernel` `0x4000:0x4000` | `boot` `0x8000:0x8000` |
| 3 | `boot` `0x8000:0x2000` | `recovery` `0x10000:0x8000` |
| 4 | `recovery` `0xA000:0x4000` | `backup` `0x18000:0x78000` |
| 5 | `system` `0xE000:0x38000` | `cache` `0x90000:0x3A000` |
| 6 | `backup` `0x46000:0x3A000` | `userdata` `0xCA000:0x100000` |
| 7 | `cache` `0x80000:0x3A000` | `kpanic` `0x1CA000:0x2000` |
| 8 | `userdata` `0xBA000:0x80000` | `system` `0x1CC000:0x80000` |
| 9 | `user` `0x13A000:0xFFFFFFFF` | `user` `0x24C000:rest` |

They agree on the first two entries' contents (`misc` at `0x2000`, `kernel` at
`0x4000`) and diverge from `boot` onwards.

The `PARMw` table is the one the **running kernel** boots with (it is in the
kernel command line), so it is the device's effective layout. The `RKAF`
table belongs to the SDK template that the **Rockchip upgrade tool** uses when
writing the package — and that template still describes `rk2818sdk`.

The first pass published only the `PARMw` table and called it "the partition
map". That is correct as the *running* layout, but incomplete: the package
also carries a second, different table, and the difference is evidence about
the SDK lineage.

---

## 6. Corrections applied to the project's own documents

| Claim | Before | After |
|---|---|---|
| SoC | "RK2918, `CORROBORATED`" / "RK2918 confirmed" | **RK29xx generation, board model `rk29sdk`** `VERIFIED`; **RK2918** `INFERRED` pending a chip id |
| RAM | 128 MiB `CORROBORATED` | 128 MiB `VERIFIED` (`RKAF` `size=128`), base `0x60000000` `VERIFIED` |
| `WAV_ADDR` | listed as a plain fact | `0x6be00000` `VERIFIED` as a value, **flagged as lying outside the 128 MiB DRAM window** — interpretation `UNKNOWN` |
| Storage | "NAND flash `VERIFIED`" | NAND-style MTD storage `VERIFIED`; **physical part `UNKNOWN`** (two conflicting `mtd_id` strings) |
| Partition map | "the partition map" | **two** partition tables: the device's (`PARMw`) and the SDK template's (`RKAF`) |
| `mtdparts=rk29xxnand` | treated as proof of NAND | driver-family name, not physical proof |

---

## 7. Open items this pass could not close

| Item | Why it is open |
|---|---|
| Hardware chip id | Not in the image; needs the device or an authoritative chip-code table. |
| Meaning of `WAV_ADDR` | Contradicted by the DRAM size; three readings remain open. |
| Which `KERNEL_IMG` stage it describes | Two candidate addresses, no discriminator in the image. |
| Physical NAND part | Both `mtd_id` strings name driver families only. |
| `rk2818sdk` vs `rk29sdk` | Needs the chip-code mapping — see `research/rk29-reference/RK29-CHIP-IDENTIFICATION.md`. |

## 8. Artefacts

| Path | Contents |
|---|---|
| `research/factory-firmware/extracted/RKAF.json` | The parsed descriptor (machine-generated). |
| `research/factory-firmware/extracted/MANIFEST.json` | Now includes `rkaf_package_descriptor`. |
| `tools/firmware-extract/extract_firmware.py` | Parses the `RKAF` block; reproduces every value here. |
| `research/rk29-reference/` | External-reference mining (chip codes, memory map, EPD chapter, media claims). |
