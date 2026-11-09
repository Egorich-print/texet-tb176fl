# Board RAM extent — teXet TB-176FL (Rockchip RK2906)

**Scope:** how much RAM the board has, where it starts, and what the two
inconsistent figures in the tree actually measure. 2026-11-09, for the first
RAM boot (`docs/flashing/RAM-BOOT-BRIEF.md` §6.2). Confidence labels are those
of `research/EVIDENCE-INDEX.md` (`VERIFIED`, `CORROBORATED`, `INFERRED`,
`UNKNOWN`, `REJECTED`).

## Summary

| # | Question | Answer | Confidence |
|---|---|---|---|
| 1 | RAM base | `0x60000000` | `VERIFIED` |
| 2 | Size — the **DDR part** | **256 MiB** (`0x60000000..0x6FFFFFFF`) | `VERIFIED` |
| 2 | Size — the **System RAM** the board's own kernel gets | **190 MiB** (`0xBE00000`, `0x60000000..0x6BDFFFFF`) | `VERIFIED` |
| 3 | Range the linker script may use | `0x60408000 .. 0x6BDFFFFF` (186 MiB, from the handover address) | `VERIFIED` |
| 4 | `0x6BDFFFFF` | the **end of System RAM**, read live from `/proc/iomem`; **not wrong** | `VERIFIED` |
| 4 | "`0x6BDFFFFF` ⇒ ~3 GB" | arithmetic slip in the task brief — the span is **190 MiB** | `REJECTED` |
| 5 | `RKAF` `size_mb: 128` | the **SDK template's** value, not this board's | `REJECTED` |

**There is no real contradiction.** "256 MiB" and "190 MiB" are two
*different quantities*: the capacity of the memory part, and the window of it
that the board's own kernel may use. The 66 MiB between them is carved up by
the board's platform resources (§2c).

## 1. Base — `0x60000000` (`VERIFIED`)

* `RKAF` `BEGIN RAM`, `research/factory-firmware/extracted/RKAF.json:32`:
  `"base_addr": "0x60000000"`; and the board's own running kernel
  (`research/device/uart/live/root-shell-20261108-iomem.txt:34`):
  `60000000-6bdfffff : System RAM` — the window *starts* at `0x60000000`.
* `E-029` (`research/EVIDENCE-INDEX.md:103`), `E-181` (`:385`).

## 2. Size

### 2a. The DDR part: 256 MiB (`VERIFIED`)

* The part is a **WINS `VP5TQ2G1635FFP-F9`** — 2 Gbit = **256 MiB**,
  128M×16, DDR3 (`E-092`, `research/EVIDENCE-INDEX.md:186`). The top mark
  names the density; no inference is left in it.
* Corroborated live by the loader's own banner (`E-205`, `:416`):
  `DDR3 ... size=256MB`. The RK2906 package has no address pin A15 and so
  cannot use 512M×8 DDR3 — the ceiling is 256M×8 = 256 MB (`E-029b`, `:104`).
* ⇒ the physical DDR spans `0x60000000 .. 0x6FFFFFFF`.

### 2b. System RAM: 190 MiB (`VERIFIED`)

Read live off the board, `research/device/uart/live/root-shell-20261108-iomem.txt:34-39`
(verbatim):

```text
60000000-6bdfffff : System RAM
  60430000-608bdfff : Kernel text
  608e2000-611f7643 : Kernel data
6be00000-6befffff : ebc buf
6bf00000-6c7fffff : win1 buf
70000000-70000000 : gpu_mem
```

`0x6BDFFFFF − 0x60000000 + 1 = 0xBE00000` = **exactly 190 MiB** — the same
figure as `E-182` (`:386`), `research/device/LIVE-CONSOLE-FACTS.md:109-121`.

### 2c. The whole map, and where the 66 MiB goes

| Region | Range | Size | Source | Confidence |
|---|---|---|---|---|
| DDR part (physical) | `0x60000000..0x6FFFFFFF` | 256 MiB | `E-092` part number; loader banner `size=256MB` | `VERIFIED` |
| System RAM | `0x60000000..0x6BDFFFFF` | 190 MiB | live `/proc/iomem` (`E-181`) | `VERIFIED` |
| `ebc buf` | `0x6BE00000..0x6BEFFFFF` | 1 MiB | kernel board data + live map | `VERIFIED` |
| `win1 buf` | `0x6BF00000..0x6C7FFFFF` | 9 MiB | kernel board data + live map | `VERIFIED` |
| `gpu_mem` | `0x70000000..0x70000000` | 0 (zero-length resource) | kernel board data + live map | `VERIFIED` |
| *unclaimed remainder of the part* | `0x6C800000..0x6FFFFFFF` | 56 MiB | arithmetic on the above | `UNKNOWN` |

The board data was re-derived here from the recovered factory kernel with the
project's own tool (`tools/kernel-recover/parse_board_data.py` on
`/tmp/texet-work/kernel_0.Image`): it declares `ebc buf` (1 MiB), `win1 buf`
(9 MiB) and a zero-length `gpu_mem` at `0x70000000` — and **no** System-RAM
resource. The RAM window comes from the **ATAG** the bootloader builds at `0x60000800`
at run time; there is no `mem=` in the command line (§4), so the size reaches
the kernel only through that tag.

## 3. `0x6BDFFFFF` — where it came from, and is it wrong?

**It came from the board itself.** It is the top of the `System RAM` line in
the live `/proc/iomem` capture of 2026-11-08
(`research/device/uart/live/root-shell-20261108-iomem.txt:34`), recorded as
`E-181` (`research/EVIDENCE-INDEX.md:385`) and analysed as `E-182` (`:386`);
the same string is quoted in `research/kernel/EBC-WINDOW-SOURCE.md:179` and
`docs/MISSION-STATE.md:978`.

**It is not wrong.** It is the top of the RAM the board's kernel may use, and
it is consistent with a 256 MiB part: the space above it is carved into `ebc buf` (1 MiB),
`win1 buf` (9 MiB) and the unclaimed remainder (56 MiB).

The claim that "other notes quote the board's RAM as ending at `0x6BDFFFFF` —
which would be ~3 GB" is an **arithmetic slip**: the span is
`0x6BDFFFFF − 0x60000000 + 1 = 0xBE00000` = **190 MiB**, two orders of
magnitude below 3 GB. No note in the tree asserts a multi-gigabyte RAM; the
only figure that *is* wrong is the RKAF template's `size_mb: 128`
(`RKAF.json:35`), which that template carries together with
`machine_model: "rk2818sdk"` (`RKAF.json:28`) — a different SoC generation from
the device's own `MACHINE_MODEL=rk29sdk` (`parameter.txt:6`). `E-029b`
already withdrew the 128 MiB figure.

## 4. Parameter-block fields relied upon (exact quotes)

From `research/factory-firmware/extracted/parameter.txt` — the device's own
block, `PARM` + u32 length + text (`E-053`, `research/EVIDENCE-INDEX.md:150`):

```text
MACHINE_MODEL=rk29sdk          (parameter.txt:6)
ATAG=0x60000800                (parameter.txt:10)
KERNEL_IMG=0x60408000          (parameter.txt:13)
WAV_ADDR=0x6be00000            (parameter.txt:14)
CMDLINE=console=ttyS1,115200n8n androidboot.console=ttyS1 init=/init initrd=0x62000000,0x800000 mtdparts=rk29xxnand:...   (parameter.txt:15)
```

* `ATAG=0x60000800` — the ATAGS block lives at `0x60000800`, **below** the
  kernel's handover address (`E-022`, `:96`).
* `KERNEL_IMG=0x60408000` — the kernel load address (`E-023`, `:97`); the
  factory `ANDROID!` headers agree (`kernel_addr=0x60408000`, `E-070`, `:162`).
* **No `mem=` anywhere in the command line** — the RAM size reaches the kernel
  only through the ATAG's memory tag.

The `RKAF` block, for contrast (`research/factory-firmware/extracted/RKAF.json:31-36`):
`"ram": { "base_addr": "0x60000000", "atag_addr": "0x60000800", "krnl_addr": "0x60008000", "size_mb": 128 }`
— `atag_addr` agrees with the device's own block; `krnl_addr` (`0x60008000`) and
`size_mb` (`128`) are the **template's** values (`E-029c`, `:105`).

## 5. What the loader's bytes add

* The loader's SDRAM guard is the `WAV_ADDR:` handler in `FlashBoot.dec.bin`,
  file `0x1620c`–`0x16214` (`E-213`):
  `add r0,r4,#0xa0000000 ; cmp r0,#0x20000000 ; pophs {r2,r3,r4,pc}`.
  It accepts an address in **`[0x60000000, 0xE0000000)`** — a generic 512 MiB
  ceiling for the SDK, **not** this board's size; it must not be used as the
  bound for a linker script.
* The ATAG memory tag (`ATAG_MEM` = `0x54410002`) occurs **nowhere** in the
  four decrypted loader blobs (`FlashBoot`, `rk29usbplug`, `RK29XX_DDR_USB_V2.0`,
  `FlashData`), searched at every byte offset — only `ATAG_CORE` and `ATAG_NONE`
  occur, once each, in `FlashBoot.dec.bin` (`0x17b74`, `0x17b78`) — so the size
  in the tag is **computed at run time**, not read out of the binaries.

## 6. Not settled, and the one measurement that would settle it

**`UNKNOWN` — the 56 MiB at `0x6C800000..0x6FFFFFFF`.** The live kernel claims
neither System RAM nor any named resource there; it is inside the part and
above the kernel's window, so it is *usable* in principle, but nothing in the
tree says what reserves it.

**The single measurement that would settle it:** read the **ATAG block** the
loader builds at `0x60000800` while it is still in RAM — dump those bytes with
the loader's own `m` verb (512 bytes per command, `E-213`/`E-210`) during a
loader-mode session. Its `ATAG_MEM` tag (`0x54410002`, 8 bytes: `start`,
`length`) states the memory window the loader itself believes in, which would
confirm the 190 MiB figure at its source and say whether the loader treats the
space above `0x6BDFFFFF` as RAM or as reserved. (Read-only, loader mode only.)

Nothing else the linker script uses is open: the base, the System RAM window
and the part's density are each `VERIFIED` (two sources, a live read, the mark).

## 7. Consequence for the linker script

`firmware/kernel/linker/board.ld` uses `ORIGIN = 0x60408000` — the handover
address (`E-023`), where `rkflashtool M 0x60408000` writes the image and
`rkflashtool B` jumps, so the vector table must be the first thing there — and
`LENGTH = 0xB9F8000` (186 MiB), the region `0x60408000..0x6BDFFFFF`.

Two deliberate choices: **the region starts at the handover address**, not at
`0x60000000` — the 4 MiB below it hold the ATAG block (`0x60000800`) and the
factory kernel's own tags (`0x60088000`), which are not ours; and **it stops
at `0x6BDFFFFF`**, not at the top of the 256 MiB part — the loader stages the
**waveform container** into the 1 MiB `ebc buf` window at `0x6BE00000` before
the jump (`E-213`: two 256 KiB reads, at `wav_addr` and `wav_addr + 0x40000`)
and the E-Ink driver reads it from there (`E-210`, `E-211`), so an image that
ran past `0x6BDFFFFF` would overwrite the waveform it is about to use.

`scripts/check-board-linker.py` enforces all of this, including that
`firmware/kernel/linker/qemu.ld` keeps its current SHA-256.

## 8. Evidence entries to add to `research/EVIDENCE-INDEX.md`

(not added here — the index is another agent's file)

* **`E-029d`** — the DRAM extent, both figures: the **part** is 256 MiB
  (`0x60000000..0x6FFFFFFF`) and the **System RAM** the board's own kernel
  gets is 190 MiB (`0x60000000..0x6BDFFFFF`, `0xBE00000`); the 66 MiB above is
  carved into `ebc buf` (1 MiB), `win1 buf` (9 MiB) and 56 MiB the live kernel
  claims for nothing. `VERIFIED` (live `/proc/iomem`, `E-181`; `E-092`) /
  `UNKNOWN` (the 56 MiB).
* **`E-029e`** — **`0x6BDFFFFF` is the top of System RAM, not a
  multi-gigabyte figure**: `0x6BDFFFFF − 0x60000000 + 1 = 0xBE00000` = 190 MiB.
  The "RAM ends at ~3 GB" reading is `REJECTED` as arithmetic.
* **`E-213a`** — the loader's SDRAM guard accepts **`[0x60000000,
  0xE0000000)`** (`add r0,r4,#0xa0000000 ; cmp r0,#0x20000000`,
  `FlashBoot.dec.bin` `0x1620c`–`0x16214`): a generic 512 MiB SDK ceiling,
  **not** this board's RAM size. `VERIFIED`.
* **`E-213b`** — the `ATAG_MEM` tag (`0x54410002`) occurs **nowhere** in the
  four decrypted loader blobs; the ATAG memory size is computed at run time.
  `VERIFIED` (exhaustive byte-offset search).
