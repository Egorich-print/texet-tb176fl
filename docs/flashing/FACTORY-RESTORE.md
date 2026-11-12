# FACTORY-RESTORE — the way back to the factory's own reader

**Date:** 2026-11-12 · **Board:** teXet TB-176FL (Rockchip **RK2906**) ·
**Status:** prepared, waiting for the owner's approval and the gesture.

This is the route to **a picture on the E-Ink that does not wait for a
multimeter**.

---

## 1. What is on the table

The book's `boot` partition held the **factory's Android boot image** until the
project wrote its own image there (2026-11-10…11). The factory's own bytes
were read from the board on **2026-11-09**, and that dump is still here:

| | |
|---|---|
| the file | `~/backups/2026-11-09-images-and-captures/factory-dumps/part-boot.bin` |
| its size | 16 777 216 B = 32768 sectors = **exactly** the `boot` partition |
| its sha256 | `05b4e7aa9179f1bc80cc4f3b7db8d3ca2544d003c23d698f9b9ca17c74f64cee` (the dump's own `SHA256SUMS.txt`, 2026-11-09) |
| what it is | an **Android boot image** (`ANDROID!`), page size 16 KiB |
| the kernel | 5 339 176 B at **`0x60408000`** — the parameter block's own `KERNEL_IMG` |
| the ramdisk | 669 120 B at **`0x62000000`** — where the kernel's cmdline expects the initrd (`initrd=0x62000000,0x800000`) |
| the kernel's header | the Rockchip kernel-image magic `0xd3f021e3` (what the magic *means* is `UNKNOWN`) |
| the ramdisk's format | gzip → cpio-newc, 1 075 200 B unpacked |

Every one of those numbers is what the **loader** reads, not what we would
like it to read: the container's own rules were confirmed against the factory's
own image (`E-235`), the header's fields were read out of the dump (`E-228`),
and the address pair is the device's own parameter block (`E-023`).

## 2. Why this is the route to a picture

The factory image carries the factory's **own** panel calibration, so the board
does not need anything we could not measure yet:

* the loader stages the **E-Ink waveform** into `0x6be00000` from the NAND's
  **OTP/SysData blocks `0x7FE`/`0x7FF`** — not from the `boot` partition
  (`research/kernel/WAVEFORM-SOURCE.md`, `E-209`, `E-213`). Those blocks were
  never touched, so the loader stages **the same waveform** it staged on
  2026-11-09.
* the loader builds the **ATAG** from the parameter block on this path (the
  exec path does not — `E-222`), so the factory's cmdline, its `initrd=` and
  its `mtdparts` all come back with it.
* on 2026-11-09 this exact state booted: the loader printed
  `wav_addr = 6be00000`, `wav = 9714`, `837315 Starting kernel...@0x60408000`,
  and the factory's own Linux came up (`E-225`).

⇒ **writing the factory dump back reproduces the 2026-11-09 boot**: the same
`boot` partition, the same `kernel` partition, the same OTP waveform, the same
parameter block. Nothing else on the board was ever touched — the writes went
into `boot` and nowhere else.

**What is `UNKNOWN`:** whether the factory's reader interface actually appears
on the glass. The 2026-11-09 boot ended in `rk29_suspend enter` (the power
key's state read as pressed), so the capture proves the factory kernel ran,
not that the panel lit. That is the one thing the visit has to find out — and
it is exactly what the owner asked to see.

## 3. What it replaces, and what it costs

Writing this back **removes the project's own image from the board**. The
project's image stays in the archive (`~/backups/2026-11-12-board14-handler/`),
and putting it back is one more write with its own approval — the approval is
bound to a sha (`E-271`), so it is a decision, not an accident.

Nothing else changes: `system`, `userdata`, `user` (the books), `recovery`,
`backup` and the parameter block are **not** touched by this write. The
factory Android will of course write to `userdata` and `cache` — that is the
device doing its own ordinary work.

## 4. The sequence

The write is **the owner's** — the project never puts `w` into a script
(`AGENTS.md`, rule 19.1). Everything else is the project's.

```bash
cd /Volumes/Netac_SSD/ai-workstation/Projects/texet-tb176fl

# 0. The book has to be in loader mode: hold HOME, then press RESET (or
#    POWER) — a power peak while HOME is held (E-251). The watcher
#    (scripts/rkflashtool-watch.sh) waits for the device.

# 1. Back up what is on the board **now**, with its hash.
python3 scripts/nand-partition-backup.py --offset-sector 0x8000 \
    --size-sectors 32768 --out ~/backups/2026-11-12-nand-boot-before-restore

# 2. Preflight the factory image — the board's own facts, not our opinion.
python3 scripts/factory-boot-preflight.py \
    --image ~/backups/2026-11-09-images-and-captures/factory-dumps/part-boot.bin \
    --expect-sha256 05b4e7aa9179f1bc80cc4f3b7db8d3ca2544d003c23d698f9b9ca17c74f64cee

# 3. The write — the owner's verb, on the owner's command:
rkflashtool w boot < ~/backups/2026-11-09-images-and-captures/factory-dumps/part-boot.bin

# 4. Read it back and compare, byte for byte.
rkflashtool r 0x8000 32768 > /tmp/tb176/readback-factory-boot.bin
python3 scripts/boot-readback-verify.py \
    --image ~/backups/2026-11-09-images-and-captures/factory-dumps/part-boot.bin \
    --readback /tmp/tb176/readback-factory-boot.bin

# 5. Power cycle, and watch: the factory's own console, and the glass.
bash scripts/session-after-write.sh --image <the factory dump> --sectors 32768 \
    --capture 300 --plan
```

**The rule that guards the write** is `scripts/factory-boot-preflight.py`: it
asks the image what it is (magic, page size, the kernel's and the ramdisk's
addresses against the parameter block and the cmdline, the kernel's header, the
ramdisk's gzip) and it refuses anything that is not the factory's own image.
Its self-test proves it can refuse: five mutations — not a boot image, the
kernel elsewhere, the ramdisk elsewhere, no gzipped ramdisk, the wrong length
— are each rejected, and the factory's image is accepted.

## 5. If the picture does not come

Then the factory path is measured and the answer is on the console: the
factory's own panel driver prints what it does (`/dev/ebc`, the waveform, the
mode), and that capture is worth more than the picture — it is the factory's
own behaviour, on this board, with this panel.

**Note:** `E-222` already killed the RAM-boot route (the loader's exec-SDRAM
is a stub and never jumps), so "run our kernel from RAM" is **not** an
alternative; the partition write is the only road to a kernel of ours on the
board, and the factory image is the only road to the factory's reader.

## 6. Record

* the artefact: `~/backups/2026-11-09-images-and-captures/factory-dumps/part-boot.bin`
  (sha256 `05b4e7aa…4f64cee`), read from the board on 2026-11-09;
* the preflight: `scripts/factory-boot-preflight.py`;
* the evidence: `E-228`, `E-235`, `E-225`, `E-209`, `E-213`, `E-222`, `E-023`,
  `E-251`, `E-271`;
* the state on 2026-11-12: the board holds the project's own image (image №14
  is approved and armed, **not** written); the factory dump is on disk and
  checked.
