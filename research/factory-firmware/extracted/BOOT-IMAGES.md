# Boot images — the factory kernel Image and ramdisk (teXet TB-176FL)

**Date:** 2026-11-12 · **Scope:** static analysis only; nothing from the
package was executed · **Tool:** `tools/firmware-extract/extract-boot-images.py`

The update package boots through an **Android boot container**, not through a
uImage or a zImage. This note says what the package actually contains, where
each piece sits, and what a RAM boot would still have to put into RAM besides
the kernel.

Companions: `research/kernel/FACTORY-KERNEL-RECOVERY.md` (the kernel itself,
its symbols and the NAND tables), `docs/flashing/RAM-BOOT-BRIEF.md` (the RAM
boot and why its route died), `research/EVIDENCE-INDEX.md` (`E-070`, `E-077`,
`E-227`, `E-228`, `E-230`, `E-231`).

---

## 1. The two boot containers

The package holds **two** `"ANDROID!"` containers, stored back to back: the
factory **boot** image and the **recovery** image.

| | container #1 — *boot* | container #2 — *recovery* |
|---|---|---|
| header offset | `0x63E40` (409 152) | `0x623E40` (6 438 464) |
| magic | `41 4E 44 52 4F 49 44 21` (`ANDROID!`) | same |
| `page_size` | `0x4000` (16 KiB) | same |
| `kernel_size` | `0x517828` (5 339 176) | same |
| `kernel_addr` | `0x60408000` | same |
| kernel payload at | `0x67E40` | `0x627E40` |
| `ramdisk_size` | `0xA35C0` (669 120) | `0x5132F2` (5 321 458) |
| `ramdisk_addr` | `0x62000000` | same |
| ramdisk payload at | `0x57FE40` | `0xB3FE40` |
| `second_size` / `second_addr` | `0` / `0x60F00000` | same |
| `tags_addr` | `0x60088000` | same |
| `name`, `cmdline`, `extra_cmdline` | empty | empty |
| `id[0..20]` | `1c58b3d5fcecb4329b9b1a099be7e45721bf8a68` | `d71ad2503a292400431805992c79959149b5fac3` |
| stored extent | `0x63E40 … 0x623E40` = `0x5C0000` B (368 pages) | — |

**The loader checksums its own images** (`E-230`): a SHA-1 over the kernel
bytes, the ramdisk bytes and eleven header words, compared with `id[0..20]`.
Recomputing it over the extracted pairs reproduces **both** stored digests
byte for byte — so the kernel/ramdisk split below is provably the pair the
loader validates, not a plausible-looking carve. (`VERIFIED`)

The containers' stored sizes fall out of the layout: one header page, 326
kernel pages, 41 ramdisk pages — 368 pages of 16 KiB = `0x5C0000`, which is
exactly the distance from the first header to the second. (`VERIFIED`)

### Which container is which

Not by position but by **content** — the ramdisk says what it is:

* **#1 is the factory boot initramfs**: `/init` (110 512 B), `/default.prop`,
  `/init.rc`, `/init.rk29board.rc`, `/sbin/adbd`, `/sbin/mke2fs`,
  `/sbin/e2fsck`, `/sbin/resize2fs`, and the board's NAND driver
  `/rk29xxnand_ko.ko` — 22 entries, 1 075 200 B unpacked. (`VERIFIED`)
* **#2 is the recovery rootfs**: `/sbin/recovery`, `/etc/recovery.fstab`, a
  whole `/system/bin` (`aplay`, `arec`, `busybox`, …), `/lib/libc.so` and the
  `/res/images` set — 92 entries, 8 845 824 B unpacked. (`VERIFIED`)

The identification is corroborated from the other end: the **device's own**
`boot` partition dump (`research/device/rkflashtool/part-boot-head.bin`) and
its `recovery` dump carry the same two `id` digests, and the device's
`boot` partition holds the kernel and the ramdisk **byte for byte** as the
package does (`E-228`). So the package's #1 *is* what the board boots. (`VERIFIED`)

## 2. The kernel

| | |
|---|---|
| file | `boot/kernel.bin` |
| size | 5 339 176 B (`0x517828`) |
| SHA-256 | `8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c` |
| load address | `0x60408000` (= the parameter block's `KERNEL_IMG`) |
| virtual base | `0xC0408000` (`E-070`) |
| type | **raw ARM Image** — no gzip, no uImage, no zImage wrapper |

This is the project's **canonical factory kernel**: the same SHA-256 that
`tools/kernel-recover/recover_factory_kernel.py` produces and that the
device's own flash holds (`E-070`, `E-071`, `E-144`). Both containers carry
the *same* bytes. (`VERIFIED`)

**The wrappers are not there** — and that is a measurement, not an assumption:
the uImage magic `27 05 19 56` (`0x27051956`) occurs **0** times in the
162 MB package, and the zImage header magic `18 28 6F 01` (`0x016F2818`)
occurs **0** times. The kernel is therefore loaded verbatim to
`0x60408000`, with no decompressor in front of it. (`VERIFIED`)

## 3. The ramdisks

| | boot | recovery |
|---|---|---|
| file (as in the container) | `boot/ramdisk-boot.cpio.gz` | `boot/ramdisk-recovery.cpio.gz` |
| size | 669 120 B | 5 321 458 B |
| SHA-256 (gzipped) | `b725f5858078096713495e299dde97675feb8ad39bdbec51f4d498c45026ec35` | `4ce2a54662d01593e14dade1236e02d273c13ba2733d2c5f2db0644d321b9ffc` |
| file (unpacked) | `boot/ramdisk-boot.cpio` | `boot/ramdisk-recovery.cpio` |
| size | 1 075 200 B | 8 845 824 B |
| SHA-256 (unpacked) | `0c42c60d0b25ffa32b12779c228c79dd797b679e6f4fd71eafaa23a612596132` | `b1997ffe33d58759cbb198970dfc8ce01c5b4c895721c0f736faebc3d5d34c47` |
| cpio | `070701` (newc), 22 entries | `070701` (newc), 92 entries |

The gzip magic `1F 8B 08` occurs **7** times in the package, but only **2** of
those are real gzip members — the two ramdisks above. The other five are byte
sequences inside other data (`system.img`, the backup area) and do not
inflate. (`VERIFIED`)

## 4. The cross-checks against the parameter block

The block sits at `0x57640` (357 952) and is parsed by the existing
`tools/firmware-extract/extract_firmware.py`:

| parameter | value | agrees with the container? |
|---|---|---|
| `KERNEL_IMG` | `0x60408000` | **yes** — equals `kernel_addr` of both containers |
| `CMDLINE` … `initrd=` | `0x62000000,0x800000` | **yes** — `ramdisk_addr` is `0x62000000`, and the boot ramdisk (`0xA35C0` B) fits inside the 8 MiB window |
| `ATAG` | `0x60000800` | see §6 — the ATAG is *not* in the image |
| `WAV_ADDR` | `0x6be00000` | see §6 — the waveform is *not* in the package either |

A container whose addresses disagreed with the parameter block would not be
the image the board loads; here they agree exactly, in both containers. (`VERIFIED`)

## 5. The `RKAF` descriptor, and the "0x" in the manifest

The descriptor at `0x2AE40` (175 680) is a **second, independent** statement
about the machine, and on this board it is a **foreign** one: it names
`rk2818sdk` / `rk28xxnand` and its RAM window says `size=128`, while the
board's own parameter block says `rk29sdk` / `rk29xxnand` and the loader
reports `DDR3 … size=256MB` (`research/boot/live/factory-boot-20261109.txt`,
`E-029b`). **The DRAM is 256 MiB**; the descriptor's 128 MB is an SDK-template
value for another board. (`VERIFIED` — the conflict is resolved by the
teardown and by the loader's own banner, not by this document's preference.)

### The file list

`package-file`, `bootloader → ../tools/RK29xxLoader(L)_V2.37.bin`,
`parameter → ../tools/parameter`, `misc → Image/misc.img`,
**`boot → Image/boot.img`**, **`recovery → Image/recovery.img`**,
`system → Image/system.img`, `backup → SELF`, `update-script`,
`recover-script`. (`VERIFIED`)

**⇒ the initrd is not a separate block in the package.** There is no initrd
entry and no initrd partition: the ramdisk is the `ramdisk` field *inside*
`Image/boot.img`, and the loader stages it at `ramdisk_addr`. (`VERIFIED`)

### The partition table, and the "0xf"

The descriptor's partition block is `part_name offset:size:flags`, sizes and
offsets in 512-byte sectors — the same unit as the `mtdparts=` line:

```
parameter  0x00000000:0x00002000:fh     system    0x0000E000:0x00038000:f
misc       0x00002000:0x00002000:f      backup    0x00046000:0x0003A000:
kernel     0x00004000:0x00004000:f      cache     0x00080000:0x0003A000:
boot       0x00008000:0x00002000:f      userdata  0x000BA000:0x00080000:
recovery   0x0000A000:0x00004000:f      user      0x0013A000:0xFFFFFFFF:
```

The **`0xf` in `research/factory-firmware/extracted/MANIFEST.json` is the
flags column, not a size.** The
manifest's parser splits the line on `:` and assumes the first field is the
name, so the name swallows the offset, and the "size" it reports is the
letter `f` read as hex — 15. The columns in
`research/factory-firmware/extracted/MANIFEST.json`'s
`rkaf_package_descriptor.partitions` are therefore shifted by one, and the
table above is the corrected reading. This is a defect in
`tools/firmware-extract/extract_firmware.py`'s `parse_rkaf()`; it has **not**
been changed here, because the manifest is a committed artefact of another
pass and regenerating it is a separate decision. (`VERIFIED` for the table,
`INFERRED` for the cause of the shift, which the parser's own code confirms.)

Note that this partition table is *not* the board's: it is the foreign
descriptor's. The board's own map is the `PARMw` one in
`research/factory-firmware/extracted/PARTITION-MAP.md` (`boot` at `0x8000`,
`recovery` at `0x10000`, …).

The descriptor's per-entry numeric fields (a partition offset and two more
words) do **not** describe this package's physical layout and are left
`UNKNOWN`; the container extents in §1 are derived from the containers
themselves.

## 6. What the kernel Image does **not** contain

The Image is code and data only. Everything that tells it what to do is
assembled by the **loader**, at boot time (`E-227`):

* **The command line.** Both containers' `cmdline` field is empty; the
  command line is the parameter block's `CMDLINE`, copied by the loader.
* **The ATAG block.** The loader builds `ATAG_CORE` at `0x60000800`,
  `ATAG_CMDLINE` at `0x60000814` and `ATAG_END` at `0x600009d4` — 476 bytes
  in all — and hands the kernel the **pointer** in `r2`.
* **The memory map.** `ATAG_MEM` is never written; the RAM size comes from
  the kernel's own compiled-in window.
* **The initrd.** The ramdisk is a separate payload at `0x62000000`.
* **The E-Ink waveform container.** `WAV_ADDR=0x6be00000` is a loader-side
  staging address, and the container itself is **not in this package** — the
  string `Einks` occurs nowhere in the 162 MB image (`E-150`). The loader
  stages it on its flash path.

The kernel reaches the initrd **through the command line**: the Image
carries the literal `initrd=` in the same string pool as
`arch/arm/mm/init.c` and as the `INITRD: 0x%08lx+0x%08lx` diagnostics, i.e.
the factory kernel parses `initrd=<address>,<size>` out of `ATAG_CMDLINE`.
(`VERIFIED` that the parser and its diagnostics are in the Image; the exact
hook — `early_param` or `__setup` — is `INFERRED`.)

## 7. Does this pair suit a RAM boot?

**As the loader's payload: yes, exactly.** The kernel is the right bytes for
`0x60408000` (`KERNEL_IMG` = `kernel_addr`), the ramdisk is the right bytes
for `0x62000000` (the command line's `initrd=`), and the pair is the one the
loader checksums. (`VERIFIED`)

**As a route: not yet, and the obstacle is the loader, not the images.**
The loader's exec-SDRAM arm — the one a RAM boot would use — is a **stub**
that parks two addresses and returns without jumping (`E-222`); the run of
2026-11-09 confirmed it on the device (the loader stayed in control, the
console said nothing, `rkflashtool v` still answered). The loader's only
working way into a kernel is its **flash path**, which reads the kernel out
of NAND and jumps to `0x60408000` with `r0=0`, `r1=2929`, `r2=0x60000800`
(`E-227`). (`VERIFIED`)

So a RAM boot with the factory kernel would have to stage, by hand:

| # | what | where | size | from |
|---|---|---|---|---|
| 1 | the kernel Image | `0x60408000` | 5 339 176 B | this note, `boot/kernel.bin` |
| 2 | the ramdisk | `0x62000000` | 669 120 B (gzipped) or 1 075 200 B (cpio) | this note, `boot/ramdisk-boot.cpio.gz` |
| 3 | the ATAG block | `0x60000800` | 476 B | **not in the package** — `ATAG_CORE` + `ATAG_CMDLINE` (the factory `CMDLINE`) + `ATAG_END` (`E-227`) |
| 4 | the handover registers | — | `r0=0`, `r1=2929`, `r2=0x60000800` | `E-227` |
| 5 | the waveform container | `0x6BE00000` | — | **not in the package at all** (`E-150`); without it the panel stays unrefreshed |

Two cautions that follow from the numbers above:

* the initrd window `0x62000000 … 0x627FFFFF` is **not** free memory: the
  loader writes one sector to `ramdisk_addr` even when `ramdisk_size` is zero
  (`E-231`), so the ramdisk and that sector share the window;
* the loader's `ATAG_CMDLINE` spans 448 bytes (112 words), and with the
  loader's own size formula `(strlen+13)>>2` that means a command line of
  **435…438** characters — about 40 characters more than the 395-character
  `CMDLINE` in *this* package's parameter block. The extra bytes are
  `UNKNOWN` (the device's parameter block may differ from the package's, or
  the loader may append to it), and anyone building the ATAG by hand has to
  settle it.

## 8. Artefacts

Written into `research/factory-firmware/extracted/boot/`:

| file | size | SHA-256 |
|---|---|---|
| `kernel.bin` | 5 339 176 | `8d4c01a8…74b5c` |
| `kernel.bin.sha256` | — | sidecar |
| `ramdisk-boot.cpio.gz` | 669 120 | `b725f585…ec35` |
| `ramdisk-boot.cpio` | 1 075 200 | `0c42c60d…96132` |
| `ramdisk-recovery.cpio.gz` | 5 321 458 | `4ce2a546…b9ffc` |
| `ramdisk-recovery.cpio` | 8 845 824 | `b1997ffe…d34c47` |
| `*.sha256` (5 sidecars) | — | `sha256sum` format |
| `research/factory-firmware/extracted/boot/boot-images.json` | — | the machine-readable inventory |

**The blobs stay out of git.** They are proprietary vendor code carved out of
the vendor's package, exactly like `extracted/carved/`, and they are larger
than 1 MB. `.gitignore` keeps the bytes out and lets the sidecars and
`research/factory-firmware/extracted/boot/boot-images.json` in — the same
bargain `research/boot/RAM-BOOT-PAYLOADS.md`
strikes for the loader payloads: *the hash is the evidence, the bytes are
reproducible*.

### Reproducing them

```bash
python3 tools/firmware-extract/extract-boot-images.py
```

The tool reads only the package, prints what it found, writes the artefacts
and their sidecars, and exits non-zero if no kernel image is found. It is
deterministic: two runs produce byte-identical files. Nothing it extracts is
ever executed — the gzip is inflated with `zlib`, the cpio is walked by hand,
and the loader's SHA-1 is reused from `scripts/make-boot-image.py` rather
than re-derived.

## 9. VERIFIED / INFERRED / UNKNOWN

| claim | label |
|---|---|
| the package's bootable items are two Android boot containers at `0x63E40` and `0x623E40` | `VERIFIED` |
| their header fields, payload offsets and sizes are as tabulated in §1 | `VERIFIED` |
| the loader's own SHA-1 over each container's bytes reproduces its stored `id` | `VERIFIED` |
| the device's own `boot` partition holds the same kernel and ramdisk bytes | `VERIFIED` |
| the kernel is a raw ARM Image; the uImage and zImage magics occur 0 times | `VERIFIED` |
| the boot container's ramdisk is the factory initramfs (`/init`, `/default.prop`, `/sbin/adbd`, `/rk29xxnand_ko.ko`) | `VERIFIED` |
| the second container's ramdisk is the recovery rootfs (`/sbin/recovery`, `/system/bin/…`) | `VERIFIED` |
| `kernel_addr` = `KERNEL_IMG` and `ramdisk_addr` = the command line's `initrd=` | `VERIFIED` |
| the boot ramdisk fits the 8 MiB initrd window | `VERIFIED` |
| the manifest's `0xf` is the RKAF flags column, and its partition columns are shifted by one | `VERIFIED` (table) / `INFERRED` (cause, confirmed in the parser's code) |
| the DRAM is 256 MiB and the RKAF descriptor's 128 MB belongs to another board | `VERIFIED` |
| the kernel parses `initrd=` from the command line | `VERIFIED` (the parser and its diagnostics are in the Image) / `INFERRED` (the exact hook) |
| the initrd is not a separate block in the package | `VERIFIED` |
| the RKAF descriptor's per-entry numeric fields describe this package's layout | `UNKNOWN` — they do not; the table in §5 and the extents in §1 come from different sources |
| why the loader's command line is ~40 characters longer than the package's | `UNKNOWN` |
| the exact hook the kernel uses for `initrd=` (`early_param` vs `__setup`) | `UNKNOWN` |
