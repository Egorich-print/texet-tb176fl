# RAM-boot payloads — the two files the mask-ROM tool takes (2026-11-09)

The project's first RAM boot hands the board its own kernel, and the mask-ROM
tool will not accept one until two Rockchip payloads have been pushed into
device RAM: the **DDR initialiser** (Rockchip's "TPL"), which brings up this
SoC's DRAM so that anything can be addressed at all, and the **USB loader**
("SPL"), which is the loader proper — it carries the per-vendor NAND flash
chip driver that has to run before Linux can touch the flash. Both are
outputs of the same carve of the factory firmware, both are proprietary
Rockchip code, and **neither is in git** — so, as with the other third-party
artefacts of this project (`research/eink/artifacts/README.md` is the model),
**the recipe is the artefact**: this document says exactly how to obtain each
blob, what its SHA-256 is, and what it is for. The hashes are the evidence;
the bytes stay out of the tree.

## 1. The payloads

| blob | file name | size | SHA-256 | what it is | verb | evidence |
|---|---|---|---|---|---|---|
| DDR initialiser ("TPL") | `RK29XX_DDR_USB_V2.0.dec.bin` | 3 840 B | `da2a4aa38eb909ed2d31d8d372d3528350dc9ebad1e662c35d388689d32b09af` | Rockchip's DDR initialiser **for this SoC**. Carries `Loader DDR Init Version 2.06` — the SDK blob for this part says 2.02, so this is the loader's own | `l` | `E-074`, `E-218` |
| USB loader ("SPL") | `rk29usbplug.dec.bin` | 56 204 B | `4eb4e884ca4d9aceaa25fdf77a169e96d6887444d3c5793eff4d63cdc84884ce` | The USB loader itself, **including the NAND flash-chip driver** it must run to initialise the flash. Carries the loader's own Rockchip SDK strings (`Micron row=…`, `AccessTime = …`) | `L` | `E-072`, `E-164`, `E-218` |

The two blobs sit **contiguous** in the RKFW package's BOOT section, together
with two more the RAM boot does **not** want: `FlashData` (4 096 B, the DDR
initialiser of the *flash-boot* path) and `FlashBoot` (111 104 B, the
bootloader + FTL) (`E-072`). All four come out of one carve.

## 2. Producing them

```bash
python3 tools/kernel-recover/recover_loader.py \
    research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img \
    /tmp/loader-out
```

* **The input is proprietary and is not in git.** The factory update image is
  162 MB and lives under `research/factory-firmware/original/`, which
  `.gitignore` excludes. It has to be obtained from the device's own flash or
  the vendor package — the carve cannot be re-run from a clean clone.
* **`/tmp/loader-out` is scratch.** The tool writes into whatever directory
  you name, and its outputs are proprietary too — they belong outside the
  tree, not in it.
* The run takes ≈ 0.24 s over the 162 MB package and writes the four blobs,
  a `*.strings.tsv` per blob and `loader-facts.json` (the SHA-256 of every
  blob, the NAND-controller window and the derived command → access-time
  table). `capstone` is needed only for the optional ARM pass.
* Nothing extracted from the firmware is executed: the tool decrypts, decodes
  and simulates a hand-written interpreter over the decoded instructions
  (`research/kernel/LOADER-NAND-RECOVERY.md` §1, §7).

`FlashBoot.dec.bin` and `FlashData.dec.bin` land in the same directory.
**They are not the `l`/`L` payloads** — do not feed them to `l` or `L`.

## 3. Confirming you hold the *decrypted* blobs

A blob can be the right size and still be ciphertext, so the check is not the
size — it is the **anchor strings**. These are Rockchip's own strings; they
survive only in the decrypted form.

| file | anchors to grep for (present ⇒ decrypted) | what the *encrypted* container looks like instead |
|---|---|---|
| `RK29XX_DDR_USB_V2.0.dec.bin` | `Loader DDR Init Version 2.06` | — |
| `rk29usbplug.dec.bin` | `Micron row=%lx,count %ld,status=%d` **and** `AccessTime = %d ns , CycleTiming = %d ns FMWAIT @0x%x` | the RKFW `BOOTf` entry header at offset 0, and **0 hits** for `Micron row`, `AccessTime` or `rk29usbplug` |

```bash
grep -ac 'Micron row=%lx,count %ld,status=%d' /tmp/loader-out/rk29usbplug.dec.bin
grep -ac 'Loader DDR Init Version 2.06'    /tmp/loader-out/RK29XX_DDR_USB_V2.0.dec.bin
```

Each must print `1`. (`-a` keeps `grep` from treating the blob as binary.)

Both anchors are measured byte-for-byte in the blobs on this host. The Micron
one ends `status=%d` — with an `=`. (`E-164` quotes it that way; `E-218`
quotes it as `status %d`, with a space, and that spelling does **not** occur
in the blob — grep for the `=` form.)

`scripts/check-loader-payloads.py` does all of this mechanically — sizes,
SHA-256 and anchors, plus a warning if the wrong file from §4 is lying
around:

```bash
scripts/check-loader-payloads.py                # defaults to /tmp/loader-out
scripts/check-loader-payloads.py /path/to/out
```

## 4. ⚠️ Do not use this file for `L`

| | |
|---|---|
| **File** | `research/factory-firmware/extracted/carved/rockchip_usbplug_loader.bin` |
| **Size** | 131 072 B |
| **SHA-256** | `669809e1751c803ae847aae7bb9fcd09ea7117bcc17874bfdf800f4fb336dd8a` |
| **What it is** | the **raw, still-encrypted** BOOT section, carved at the *container* level by `tools/firmware-extract/extract_firmware.py` |
| **Why it is wrong** | it begins with the RKFW `BOOTf` entry header and contains **none** of the loader's anchor strings — 0 hits for `Micron row`, `AccessTime` and `rk29usbplug` |

Handing that file to `L` would send the ROM **128 KiB of ciphertext** in
place of a loader. It is a *container*, not a payload: the payload is inside
it, RC4-encrypted, and only the carve in §2 produces it in the clear
(`E-218`).

The same applies in the other direction: a blob whose anchors are **missing**
is encrypted, and a blob whose size is 131 072 B is the container, not the
loader.

## 5. Why the blobs stay out of git

Both files are Rockchip's proprietary code, carved out of the vendor's
factory firmware. `.gitignore` keeps the whole of
`research/factory-firmware/extracted/carved/` (and `research/factory-firmware/original/`)
out of the tree — **the rule already exists; nothing needs to be added to
it**, and no blob may be copied into the repository.

What is committed instead is this recipe and the two SHA-256, which are
exactly as good as the bytes for a reader's purposes: a hash identifies the
payload, and the *command* in §2 reproduces it from the proprietary input.
That is the same bargain the E-Ink waveform artefacts strike
(`research/eink/artifacts/README.md`).

## 6. How the payloads are handed over — the two verdicts that must not be re-derived

The tool's **usage text** is misleading on two points, and both decide
whether the RAM boot runs at all. Read from the tool's own source (the
SourceForge 6.1 tarball, SHA-256
`2bc0ec580caa790b0aee634388a9110a429baf4b93ff2c4fce3d9ab583f51339`, the
tarball the Homebrew formula builds and installs) — `E-217`:

1. **The payloads arrive on stdin, not as a file argument.** For `l` and `L`
   the argument parser *rejects* any extra argument (`if (argc) usage();`),
   and the bytes are read from `fd 0` in 4096-byte chunks. The usage line
   `rkflashtool l <file` is misleading in this build: passing a filename makes
   the tool print its usage and exit. The working form is
   `rkflashtool l < ddr_init.bin`.
2. **Nothing is decrypted.** `l` and `L` send the bytes as they are (plus a
   CRC16 the tool appends itself), through the vendor control transfers
   `12/1137` and `12/1138`. The file must therefore already be the
   **decrypted** loader — the tool cannot turn ciphertext into a loader. This
   is exactly why §3's anchor check and §4's rejection matter.

## 7. What is still unknown

**What the loader itself does with `B`'s two addresses is a separate,
still-open question** — it is the loader's code, not the tool's, and it is
written up in its own note. Nothing about it is settled here, and nothing in
this document should be read as an answer to it. The two payloads above are
necessary for the RAM boot; they are not sufficient to predict how the
loader hands over.
