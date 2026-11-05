# EPD reverse-engineering method — what was done, and how to redo it

**Date:** 2026-10-31 · **Scope:** method only. Register values and addresses
live in `research/eink/EPD-ABI-AND-MODES.md` and the `rk29-reference/` docs;
this file deliberately separates the two.

This is (a) the exact procedure used on the teXet factory image, so any
result can be reproduced or extended, and (b) the transfer of the
onyx-rc2-ebc study's method to this target.

---

## Part 1 — Procedure used on the TB-176FL factory image

All work happened on copies; the original image was only ever opened
read-only. Tools: `python3` + `capstone` + `pyelftools` (venv at
`/tmp/texet-venv`), no radare2/Ghidra needed.

### Step 1 — Container decode with authoritative struct layouts

Do **not** hand-derive Rockchip container headers. Clone `rkdeveloptool`
(rockchip-linux/rkdeveloptool) and use its packed structs verbatim:
`STRUCT_RKIMAGE_HEAD` (the `RKFW` header at 0), `STRUCT_RKBOOT_HEAD` (the
`BOOTf` header) and the `rk_boot_entry` arrays. Validate by cross-checking
`dwBootOffset/dwBootSize/dwFWOffset/dwFWSize` against signature-anchored
facts (RKAF at 0x2AE40, PARMw at 0x57640). On this image the decode is exact:
BOOT section `[0x66, 0x2AE40)`, four loader entries whose offsets/sizes are
perfectly contiguous, 4 CRC bytes at the end.

*Gotcha:* the entry struct here is 57 bytes, not the 54 of the merger header —
derive field positions from entry-size and contiguity, not from the struct
you expect.

### Step 2 — Decrypt the loader blobs (RC4)

Factory loader blobs (471/472/FlashData/FlashBoot) are RC4-encrypted: strings
come out empty while the SDK equivalents are readable. The key is the
Rockchip constant in `rkdeveloptool crc.cpp P_RC4` (16 bytes).

**The variant is per entry, not per class** (measured 2026-11-05, `E-163`):

| entry | variant |
|---|---|
| 471 `RK29XX_DDR_USB_V2.0` | whole-blob |
| 472 `rk29usbplug` | **whole-blob** |
| `FlashData` | per-512-byte-sector (re-key each sector) |
| `FlashBoot` | per-512-byte-sector |

**How to tell, and why the obvious test lies.** A whole-blob decryption of a
per-sector blob yields *no* recognisable strings — but its printable-byte
ratio still looks healthy (random bytes are ~37 % printable), so "is it
printable?" is not a test. The reverse trap is worse: a per-sector decryption
of a whole-blob blob gets the **first sector right**, so "the head looks like
code" is not a test either. The only reliable signal is the count of
*recognisable Rockchip SDK strings* (anchors), which is what
`tools/kernel-recover/recover_loader.py` uses; it refuses to continue unless
every anchor of the entry appears.

This is RK-tooling folklore made concrete; always verify by output quality,
never by assumption.

### Step 3 — Carve the kernels from the Android boot images

*(Since the R1 pass this is automated: `tools/kernel-recover/recover_kernel.py
<img> <outdir>` carves both Images and recovers the kallsyms table to
`System.map` with marker-anchored validation; `disasm.py` in the same
directory is the annotated disassembler used by every step below.)*

The kernels are **uncompressed Images inside two `ANDROID!` bootimg headers**
(16 KiB pages) — find the headers, read `kernel_size/kernel_addr/ramdisk_*`
from them, carve exactly. Cross-check: `kernel_addr` must equal the parameter
block's `KERNEL_IMG`, `tags_addr` must equal the tree's `params_phys`. Here
both images proved byte-identical, halving the work.

*Gotcha:* the RKFW package stores kernels in the firmware section with no
zImage magic — a signature scan for `0x016f2818` finds nothing. The bootimg
header, not the Image magic, is the anchor.

### Step 4 — Recover kallsyms (the linchpin)

A factory Android kernel almost always ships `CONFIG_KALLSYMS`. Recovery gives
a symbol-accurate `System.map` and turns disassembly from guesswork into
reading. Layout in 2.6.32 (all offsets relative to the Image):

```
kallsyms_addresses : NUM × u32 (non-decreasing VAs, first = Image VA base)
kallsyms_num_syms  : u32 (== NUM)
kallsyms_names     : Σ (u8 len + len token bytes)
kallsyms_markers   : ceil(NUM/256) × u32 offsets into names
kallsyms_token_table: 256 NUL-terminated strings
kallsyms_token_index: 256 × u16
```

Robust procedure (what actually worked here after two false starts):

1. Find the addresses array by scanning for long **non-decreasing** u32 runs
   in kernel VA space (0xC0000000–0xC4000000), anchored by
   first entry == Image VA base (0xC0408000 here).
2. `num_syms` is the u32 at the aligned end; require it to equal the counted
   entries exactly.
3. **Anchor names parsing with the markers array** — parse names
   block-by-block, resetting to `names_start + markers[i]` every 256
   symbols. A naive linear parse desyncs on one bad length byte and poisons
   everything after; the marker reset quarantines drift per block.
   Validate: 100% of block starts must match the parsed offsets, and the
   final block must end exactly at the markers section.
4. Token table sits right after markers (256 strings), token index after it;
   verify `token_index[i]` round-trips to `token_table[i]`.
5. Decode names; split type char (first) from name. Sanity-check:
   `>99%` of names must match `^[A-Za-z_$][A-Za-z0-9_$.]*$` and the first
   symbols must be `stext/_stext/__init_begin` at the Image base.

*Gotcha found:* `num_syms` appears twice in this image (an aligned copy and
padding); the marker anchors are the ground truth, not the first plausible
value.

### Step 5 — Cross-references, then targeted disassembly

With symbols restored, the workflow is cheap:

1. **Xref scan**: decode every `BL` in the Image, bucket by target — answers
   "who calls X" for exported hooks (`set_epd_info` ← `rk29fb_probe` +
   `rk29_ebc_probe`; `epd_lut_from_spi/nand_init` ← probe with a conditional).
2. **Function-level capstone disassembly** with three annotations: branch
   targets → symbols; `ldr rX, [pc, #imm]` → literal pool value; pool values
   that are VAs → symbol names. ~100 lines of Python (`/tmp/texet-work/disasm.py`).
3. **Literal-pool string resolution** for `clk_get`, `printk`, `request_irq`
   arguments — clock names, resource names and format strings fall out
   directly.
4. **Board-data dumps**: search the image for a known constant
   (e.g. the EBC base `0x10114000`); platform resource structs
   `{start, end, name, flags}` sit around it and give the IRQ and sibling
   resources (`"ebc irq"` = 47, `"ebc buf"` = `0x6BE00000`).

### Step 6 — Reading order that pays off (EBC-specific)

1. `rk29_ebc_probe` — resources, ioremaps, clocks, IRQ, buffer pool, and the
   LUT-source branch (`get_lut_position`).
2. `set_epd_info` — panel geometry constants (600×800 here — the factory's pair is 0x320 = 800 scan lines, 0x258 = 600 pixels per line) and the shared
   info struct.
3. `ebc_io_ctl` — the ioctl switch (`cmd − base`, jump table), struct sizes
   (`copy_to_user`/`copy_from_user` lengths), notifier/wait logic.
4. `ebc_register_update` — the mode jump table and per-mode op calls.
5. `epd_lut_data_get` / `epd_lut_from_*_init` — temperature clamping,
   per-mode table bases, record format, decompression calls.
6. `rk29_ebc_irq` / `ebc_thread` / `ebc_frame_start` — the register write
   sequence and IRQ ack bits.
7. Only then: the small register setters (`ebc_*_set`) to pin offsets to
   writers.

### Standing rules (unchanged from MISSION-002)

* Nothing extracted is executed. Every address cited is backed by a symbol
  or a resource dump; anything less is `UNKNOWN`/`INFERRED`.
* The original image is never written; everything derives through the
  extractor or read-only carving.

---

## Part 2 — Method transfer from onyx-rc2-ebc (RK3026)

The onyx study attacked a *later* SoC (RK3026) with no source; its method
transfers, its values do not. What was adopted here, and what remains on the
shelf for hardware-day:

**Adopted (this pass):**
* *Start from the shipped kernel image, not from vendor sources* — the
  factory kernel is the ground truth for the ABI; public trees are for
  cross-checking platform constants. ✓ used.
* *kallsyms recovery first* — the onyx doc's insistence on symbol recovery
  before any disassembly is what made this reconstruction tractable. ✓ used.
* *Structural correspondence checks* — onyx validates a recovered ABI by
  shape (mode-number ranges, buffer-pool layout, LUT entry sizes). Here: the
  0–12 mode range and the 4-bpp pool matched the onyx model, which is
  corroborating evidence, not proof. ✓ used.
* *Ioctl-first documentation* — the user-kernel boundary is the stable,
  testable contract; register work rests on it. ✓ used.

**On the shelf (needs hardware or deeper RE):**
* *Unicorn emulation of single functions* — onyx runs extracted functions
  (e.g. LUT analyzers) under Unicorn with stubbed MMIO. Next use here:
  emulate `zip_decode` to confirm the vendor compression without executing
  the binary natively, and emulate `epd_lut_analying` over a dumped waveform.
* *Register readback validation* — onyx confirms recovered register writes by
  reading the block back on device. Here: `BLOCKED_HARDWARE`; the write set
  in `EPD-ABI-AND-MODES.md` §5 is the best software-only statement.
* *kallsyms-from-scratch recipes (Ghidra headless, struct offsets)* — not
  needed; capstone + the marker-anchored parser covered it.

**Explicitly NOT transferred:** every RK3026 register address, timing value,
panel/PMIC sequence, and memory address from the onyx study. The overlapping
*numbers* (mode range 0–12, notifier-based fb coupling) are corroborating
shape, and are labelled as such wherever cited.
