# P0 — Factory Evidence for the Hardware Identity

> ⚠️ **SoC correction (2026-11-03, teardown):** the SoC on this board is a **Rockchip
> RK2906** — `VERIFIED`, from the chip's top mark `Rockchip RK2906 APSB284 1347` —
> **not** an RK2918. RK2906 and RK2918 are different dies, so every address mined
> from the public RK2918 tree is *RK2918-flavoured* and unconfirmed for this board.
> The NAND is a **Micron 4 GB x8 MLC TSOP-48**, the DRAM is **256 MiB**, and the
> board carries `TX/RX/3.3V/GND` serial-console pads. Full evidence:
> `research/device/TEARDOWN-EVIDENCE.md`; index rows `E-002b`, `E-008b`, `E-029b`,
> `E-090`–`E-095`.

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
* ~~The physical part is most likely **RK2918**. `INFERRED`~~ **REJECTED
  2026-11-03 (teardown): the part is a Rockchip **RK2906**.** `VERIFIED` from
  the chip's top mark, cross-checked by the factory kernel's Vivante GPU
  (`E-002b`).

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

> **Updated 2026-10-31.** This section originally concluded that the board had
> 128 MiB and that `WAV_ADDR` could not be a DRAM address. **Both were wrong**,
> and both errors came from the same mistake: treating the `RKAF` template's
> values as this board's values. The corrected resolution is below.

### The trap: the `RKAF` block is a *template*, not a board description

The `RKAF` descriptor carries the **SDK template**, and its own
`MACHINE_INFO` says so: `machine_model=rk2818sdk`, `machine_id=1616`, and a
partition table that differs from the device's. `BEGIN RAM size=128` belongs
to that template — it is the RK28xx-era reference board's DRAM size, not the
teXet's.

Confirmed independently against Rockchip's own tooling: `rkparameters` v6.1
regenerates the factory parameter block byte-compatibly (`PARM` + u32 length
+ text) and emits the **identical** `MACHINE: 2929`, `MACHINE_ID: 007`,
`ATAG: 0x60000800`, `KERNEL_IMG: 0x60408000` and `CHECK_MASK: 0x80` for
*its own default reference board*. Those fields are **SDK constants**, and
only `MACHINE_MODEL` is board-specific — and even that names an SDK, not a
chip. See `research/rk29-reference/PARAMETER-BLOCK-VALIDATION.md`.

### The device's DRAM: ≥ 192 MiB (a 256 MiB density)

The decisive fact is device-side and comes from the factory kernel's board
data: the platform resource **`"ebc buf"` = `0x6BE00000..0x6BEFFFFF`** (1 MiB),
ioremapped by `rk29_ebc_probe` and parsed by the EBC driver as its waveform
source. For that window to hold real data, DRAM must cover `0x6BF00000`, i.e.
**≥ 192 MiB** — and the next commercial JEDEC density above 192 MiB is
**256 MiB**. There is no `mem=` in the command line; the size reaches the
kernel through the ATAG block from the bootloader.

| Item | Value | Confidence |
|---|---|---|
| DRAM base | `0x60000000` | `VERIFIED` (RKAF `BEGIN RAM` + kernel tree `rk29_iomap.h` `RK29_SDRAM_PHYS`) |
| DRAM size, this board | **≥ 192 MiB (a 256 MiB density); exact total `UNKNOWN`** | `INFERRED` (strong) |
| The `RKAF` `size=128` | the **SDK template's** value — not this board's | `VERIFIED` (same template section names `rk2818sdk` and a different partition table) |

### `WAV_ADDR = 0x6be00000` — RESOLVED

It is **the EBC waveform buffer base**, and it is a genuine device address —
the very same address as the kernel's `"ebc buf"` platform resource. The
bootloader populates it from NAND (`wav_addr = %x` in the decrypted
`FlashBoot`).

The original "62 MiB past the end of a 128 MiB DRAM" contradiction was an
artefact of trusting the template's 128 MiB. With the real size (≥ 192 MiB)
the address lands comfortably inside DRAM, and the field is explained rather
than merely present.

**This is the strongest available confirmation that `WAV_ADDR` is meaningful
on this board** — it is the one parameter that the newer SDK tool added
precisely because the E-Ink path needs it.

### The kernel address also differs between the two documents

| Field | `PARMw` | `RKAF` | Note |
|---|---|---|---|
| ATAG | `0x60000800` | `0x60000800` | agree — but both are SDK constants |
| Kernel | `KERNEL_IMG = 0x60408000` | `krnl_addr = 0x60008000` | two candidates; `0x60408000` matches where the kernel is actually loaded in the factory image |
| RAM size | — | `128` | template value, **not** this board's |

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
| SoC | "RK2918, `CORROBORATED`" / "RK2918 confirmed" | **RK2906** `VERIFIED` (teardown, 2026-11-03); the RK29xx generation and board model `rk29sdk` were already `VERIFIED` (`E-002`, `E-002b`) |
| `MACHINE: 2929` | treated as part-level evidence | **SDK constant** — the vendor's own tool emits it for its default board (`E-053`) |
| `ATAG`, `KERNEL_IMG`, `CHECK_MASK`, `MACHINE_ID`, `MANUFACTURER`, `MAGIC` | listed as device facts | **SDK constants** (`E-053`) |
| DRAM size | 128 MiB `VERIFIED` (from `RKAF`) | **≥ 192 MiB, likely 256 MiB**, `INFERRED` (strong); the 128 MiB was the template's (`E-029b`) |
| `WAV_ADDR` | listed as a plain fact | **RESOLVED** — the EBC waveform buffer at `0x6BE00000..0x6BEFFFFF`, a genuine device address (`E-024`) |
| `COMBINATION_KEY` | recorded as set | **commented out — not set** (`E-026`) |
| Storage | "NAND flash `VERIFIED`" | NAND-style MTD storage `VERIFIED`; **physical part `UNKNOWN`** (two conflicting `mtd_id` strings, `E-008b`) |
| Partition map | "the partition map" | **two** tables: the device's (`PARMw`) and the SDK template's (`RKAF`), and the device's is **reproduced by the vendor tool** (`E-008c`, `E-054`) |

## 7. Open items this pass could not close

| Item | Why it is open |
|---|---|
| Hardware chip id | **Narrowed to the family** (`emSupportChip = 0x50` = `RK29_DEVICE`, no sub-chip selector). The part itself still needs the device or a chip-code table. |
| Meaning of `WAV_ADDR` | **CLOSED** — it is the EBC waveform buffer (`0x6BE00000..0x6BEFFFFF`). |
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
