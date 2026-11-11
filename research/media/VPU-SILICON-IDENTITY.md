# The VPU's silicon identity — and why there is no "HW ID → capabilities" table

**Date:** 2026-11-12 · **Scope:** MISSION-002 P4 (hardware H.264), static work only.
Nothing was executed on the board; every number below comes from an artefact in
this repository or from the live factory boot log this project already holds.

**Confidence vocabulary:** the project's own (`research/EVIDENCE-INDEX.md`):
`VERIFIED` = read directly out of the artefact at the stated offset;
`CORROBORATED` = two independent artefacts agree; `INFERRED` = a conclusion
from verified facts with the reasoning stated; `UNKNOWN` = not established.

---

## 1. The question, and the answer

The open item in `research/media/RK29-VPU-REVERSE.md` §j.1 was:

> *Silicon identity. Which `dec_hw_ids` value does the TB176FL's VDPU actually
> report?*

and the task behind it was to find the table that maps the hardware ID to the
chip's capabilities.

**Both are now closed, and the second one closes as a negative: there is no
such table.** The capability list is not a lookup keyed by the hardware ID —
it is *decoded from registers the silicon fills in*, and the hardware ID is
used by the code for one purpose only: to tell **which generation** of the
codec it is talking to. Two independent implementations of that decoding
exist in this project's artefacts, and they agree bit for bit:

* the factory kernel's `vpu_service_init` (the board's own copy, VA
  `0xC040DBB8`; the public RK2918 tree's `vpu_service.o` is the same code),
  and
* the factory user-space client `libvpu.so`, in `vpu_get_dec_info` (`0x17EC`,
  0x3A0 B) and `vpu_get_enc_info` (`0x1B8C`, 0x5C B).

### 1.1 The board's identity (`VERIFIED`)

The live factory boot log this project already holds
(`research/boot/live/factory-boot-20261109.txt`, the capture whose SHA-256
`638a39bf…` is recorded by `E-225`) says, at lines 110–113:

```
.[    0.794483] VPU_SERVICE: HW ID = 0x67311148.
.[    0.799186] VPU_SERVICE: Compatible HW found at 0x10104200.
.[    0.805374] VPU_SERVICE: HW ID = 0x82701110.
.[    0.810076] VPU_SERVICE: Compatible HW found at 0x10104000.
```

⇒ the **decoder** is `0x67311148` (upper half `0x6731`, the last entry of
`dec_hw_ids`) and the **encoder** is `0x82701110` (upper half `0x8270`, the
last entry of `enc_hw_ids`). The decoder's ID was previously reported as
lost; it was in the log all along — the earlier reading had only picked up
the encoder's line.

`vpu_service_check_hw_id` (VA `0xC0446974`) is the code that prints those
lines, and it is unambiguous:

```
c0446984  ldr  r3, [r4, #8]      ; r4 = the device; r3 = its ioremapped window
c044698c  ldr  r7, [r3]          ; the hardware ID register is at OFFSET 0
c0446994  bl   printk             ; "VPU_SERVICE: HW ID = 0x%08x"
c044699c  lsr  r7, r7, #0x10      ; the comparison uses the UPPER 16 bits
c04469a8  ldrh r3, [r5], #-2      ; walk the u16 table
c04469b0  cmp  r7, r3
```

⇒ the ID register is the **first word of the window** (`0x10104200` for the
decoder, `0x10104000` for the encoder), and the driver compares its **upper
half** against `dec_hw_ids` / `enc_hw_ids`.

### 1.2 What the ID is *not* used for (`VERIFIED`)

Inside `vpu_get_dec_info` the hardware ID is compared against **three**
constants — and only these:

| constant | where | meaning |
|---|---|---|
| `0x6731` | `libvpu.so` `0x1884`; kernel `0xC040DE7C` | "this is the old generation" |
| `0x818F` | `libvpu.so` `0x1894`; kernel `0xC040DE90` | "this is newer than the 4K generation" |
| `0x916F` | `libvpu.so` `0x18D0`; kernel `0xC040DED0` | "this is newer than the 10-bit generation" |

The three comparisons fold into two flags — `old` (`0x6731`, or newer than
`0x818F`) and `new` (`0x6731`, or newer than `0x916F`) — and those flags only
ever do three things:

1. clear the JPEG-extension bit (`old == 0`);
2. gate the REAL-video bits of the second configuration register (`new != 0`);
3. mark the reference-picture buffering of the `0x6731` generation with a
   third bit (value 8) that the public header does not name.

**Nothing else.** The *codecs the chip can do* and the *width it can do them
at* come from the configuration and fuse registers, never from the ID.

### 1.3 The capability registers (`VERIFIED`)

The decoder's window (`vdpu_io`, `0x10104200`, 404 B = 101 words) carries:

| swreg | address | what | who reads it |
|---|---|---|---|
| 0 | `0x10104200` | hardware ID | `check_hw_id` |
| 40 | `0x101042A0` | `VPU_PP_HW_SYNTH_CFG` | the PP's functions and width |
| 41 | `0x101042A4` | `VPU_PP_HW_FUSE_CFG` | the PP's fuses and width |
| 50 | `0x101042C8` | `VPU_DEC_HWCFG0` | the codecs and the width field |
| 51 | `0x101042CC` | `VPU_DEC_HWCFG1` | the second half of the codecs |
| 57 | `0x101042E4` | `VPU_DEC_HW_FUSE_CFG` | the fuses and the width ladder |

The encoder's window (`hx280enc`, `0x10104000`, 384 B = 96 words) carries its
hardware ID at word 0 and its configuration at word 63 (`0x101040FC`).

The public RK2918 tree's header names every one of those indices
(`arch/arm/mach-rk29/include/mach/vpu_service.h`, commit
`39c3d4980d3a7451d5d7e0d7f64feb03f5516d72`, SHA-256
`fa161e196855c7af7c8ca491b70d1e9f4da32c26308811df260351e5392666b8`):

```c
#define VPU_DEC_HWCFG0              50
#define VPU_DEC_HWCFG1              51
#define VPU_DEC_HW_FUSE_CFG         57
#define VPU_PP_HW_SYNTH_CFG         40
#define VPU_PP_HW_FUSE_CFG          41
```

⇒ the header's names and the binary's indices agree (`CORROBORATED`).

### 1.4 The width, and how the two widths are chosen (`VERIFIED`)

The maximum decoding width is an **eleven-bit field** in `VPU_DEC_HWCFG0`
(bits 0..10 — the code masks it by shifting the register left and right by
21, which keeps bits 0..10 and discards the rest), and it is **capped** by
the fuse ladder in `VPU_DEC_HW_FUSE_CFG`:

| fuse bit | width |
|---|---|
| 15 | 1920 |
| 14 | 1280 |
| 13 | 720 |
| otherwise | 352 |

The post-processor's width comes from its own fuse register (`swreg 41`) by
the same ladder, and the post-processor only exists at all when the decoder
fuse's bit 16 **and** the PP fuse register's bit 31 are both set.

---

## 2. The tool that reads it, and why it runs the vendor's code

`tools/media/vpu-caps.py` answers "what can this board's codec do?" from the
register values. It does **not** re-implement the decoding: it runs the
factory's own machine code under Unicorn and reports what the factory's code
reports.

**Why that choice** (`VERIFIED`, and it cost three wrong answers to learn):
the two instructions that adjust the post-processor's function mask take
their constant from the **literal pool**, and `objdump` resolves that pool
wrongly — it prints `and r3, r3, #-33554432` where the effective mask is
`0xFC000000`. A hand-written decoder that trusts the disassembler gets those
masks wrong and nobody notices, because the wrong value still looks like a
mask. Running the vendor's own code cannot be wrong about itself.

The tool's `--selftest` proves the mapping **on the vendor's machine code**:
it sweeps every bit of every input register and checks that the field the bit
moves is the field the public header says that bit belongs to. The result:

```
ok   the field table agrees with the vendor's header
ok   the vendor's own code moves each field with the bit the header names
ok   the maximum-width field is eleven bits wide
ok   the board's decoder (0x6731) and encoder (0x8270) IDs are accepted
ok   the factory's own decoder ran on every probe
```

### 2.1 Two findings the sweep produced that the disassembly alone did not

* **The width field is eleven bits, not twenty-one.** The code shifts the
  register left and right by 21; `(x << 21) >> 21` keeps **11** bits, not 21.
  A decoder that "masks with 0x1FFFFF" is wrong.
* **A chip older than `0x818F` leaves the function early.** At `0x1958` the
  code branches straight to its exit when the `old` flag is zero — so such a
  chip **never consults its fuses at all** and reports its configuration bits
  raw, with its width uncapped. The board's own chip (`0x6731`) is not in
  that branch: its `old` flag is set, so the fuses do apply.
* The branch that is *supposed* to let the progressive-JPEG fuse overrule
  the configuration register is **dead code**: the store it guards is
  `streq` on a register that is never zero at that point, so the value `2`
  ("JPEG progressive") survives whatever the fuse says.

---

## 3. The artefact, and how it was recovered

`libvpu.so` is a file of the factory `system` partition:

| what | value |
|---|---|
| path in the filesystem | `/lib/libvpu.so` |
| inode | 421 |
| size | 21 980 B |
| SHA-256 | `d2f0db7fe82af66b7d0cbb0460e59fb3eeebe8060f1498b9a7f2c7d1481b9dc8` |
| data blocks in the `system` image | 103 617 … 103 639 (22 blocks, **not contiguous**) |
| first block's offset in the factory image | `0x7584240` |

The factory image is
`research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img`
(162 494 052 B, SHA-256 `1804e8b4…`); its `system` partition starts at image
offset `0x1053E40` and is an ext2+journal filesystem
(UUID `f9798520-015e-4328-aec4-67e245a34c5d`, label `system`).

**The trap that cost an hour** (`VERIFIED`): the file is *not* stored
contiguously, so carving "21 980 bytes at `0x7584240`" yields the library's
**first block followed by unrelated filesystem data** — a blob whose ELF
header looks plausible, whose symbol strings are right and whose code is
zeroes. The library was recovered correctly only by walking the filesystem.

`tools/kernel-recover/ext3.py` is that walker: a read-only ext2/ext3 reader
(no dependencies, no mounting, no `debugfs`), with `ls`, `stat` and `cat`
commands. Its superblock offsets are the revision-1 ones — `s_def_resuid` and
`s_def_resgid` are two bytes each, so `s_first_ino` is at `0x54` and
`s_inode_size` at `0x58`; and the group descriptor table is located by
checking that every descriptor holds plausible block numbers rather than by
trusting `s_block_group_nr`, which on a 1 KiB-block filesystem names the
*backup* table.

---

## 4. What is still unknown, and what it would cost

`UNKNOWN` — the **contents of the five decoder registers and the two encoder
registers on this board**. Nothing in this repository contains them: they
are silicon state, read at run time.

That is the whole of what is missing. The decoding is finished; only the
read is not. Six words at six addresses would close it:

```
0x10104200   decoder hardware ID        (already known: 0x67311148)
0x101042A0   VPU_PP_HW_SYNTH_CFG
0x101042A4   VPU_PP_HW_FUSE_CFG
0x101042C8   VPU_DEC_HWCFG0
0x101042CC   VPU_DEC_HWCFG1
0x101042E4   VPU_DEC_HW_FUSE_CFG
0x10104000   encoder hardware ID        (already known: 0x82701110)
0x101040FC   encoder HW CONFIG
```

and then `tools/media/vpu-caps.py --regs …` prints the factory's own answer:
the 19 fields of `VPUHwDecConfig_t` and the 9 of `VPUHwEncConfig_t`.

**That read is not part of the next board visit.** The reader is for a
hardware H.264 decoder; this project is an e-ink reader whose missing
numbers are the VCOM rail, the price of a refresh phase and three
photographs (`E-261`, `E-295`, `E-321`). A VPU probe would cost a new image,
a new SHA-256 and a new approval from the owner (`E-271`) for no simulator
number at all. **⇒ the right order is: the E-Ink numbers first, the video
codec only if the reader ever needs one.**

---

## 5. What this changes for the project

* `research/media/RK29-VPU-REVERSE.md` §j.1 ("silicon identity") is **closed**:
  the decoder is `0x6731`, the encoder is `0x8270`, both read out of the
  board's own boot log.
* The "HW ID → capabilities table" is **REJECTED as a premise**: the factory
  code does not contain one. A search of the whole 162 MB factory image for
  `maxDec`, `maxEnc`, `maxPp`, `maxDecPicWidth`, `maxDecSupport`,
  `maxEncSupport` and `maxPPWidth` returns **zero** hits (`VERIFIED`, the
  negative) — the capability structure is never named in the firmware; its
  fields are named only in the public header.
* P4's remaining work is therefore *not* more reversing of the user-space
  client: the client, the driver and the hardware's own naming are all read
  out. What remains is a **run-time read of six words** — and the honest
  answer about the codec's real capability list is `UNKNOWN` until that read
  happens.
* A second, cheap lesson worth keeping: the factory's `libvpu.so` is a
  **stripped** library whose section headers are zeroed — `objdump -T` finds
  nothing, `objdump -p` reads the dynamic section out of the string table.
  Reading it needs the program headers (or a dynamic-tag walker), and its
  *code* needs the bytes as they are, not as a disassembler renders them.

---

## 6. Artefacts and commands

```bash
# the library, out of the factory image
python3 tools/kernel-recover/ext3.py \
    research/factory-firmware/extracted/carved/system.img ls /lib | grep vpu
python3 tools/kernel-recover/ext3.py \
    research/factory-firmware/extracted/carved/system.img cat /lib/libvpu.so > /tmp/tb176/vpu/libvpu.so
shasum -a 256 /tmp/tb176/vpu/libvpu.so

# the tool's own check, against the vendor's machine code
python3 tools/media/vpu-caps.py --selftest --libvpu /tmp/tb176/vpu/libvpu.so

# the factory's own decoder, on any register set
python3 tools/media/vpu-caps.py \
    --image research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img \
    --regs hwid=0x67311148,hwcfg0=0,hwcfg1=0,fuse=0,pp_synth=0,pp_fuse=0,enc_cfg=0
```

**Licence note.** `libvpu.so` is a vendor blob and stays git-ignored; it is
described here, never committed. The public header quoted in §1.3 is
Rockchip's, GPL-2.0, and is quoted as a fragment with its commit and
SHA-256 (`research/references/REFERENCES-MANIFEST.md`).

**Evidence index:** `E-326`.
