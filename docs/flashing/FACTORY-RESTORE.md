# FACTORY-RESTORE — the way back to the factory's own reader

**Date:** 2026-11-12 · **Board:** teXet TB-176FL (Rockchip **RK2906**) ·
**Status:** **written 2026-11-12** — the factory's own bytes are on the board,
the read-back passed the loader's own digest and all nine of its rules, and
the board booted the factory's own stack (`E-352`, §6, §9). The write and its
approval are now **the agent's**, under the standing authorisation of
2026-11-12 (`research/device/write-authorisation.json`); the owner-gate this
document used to describe was lifted on the same day.

This is the route to **a picture on the E-Ink that does not wait for a
multimeter** — and the rehearsal says the loader will take the result.

---

## 1. What is on the table

The book's `boot` partition held the **factory's Android boot image** until
the project wrote its own container there (2026-11-09…11). The factory's own
bytes were read from the board on **2026-11-09**, and that dump is still here:

| | |
|---|---|
| the file | `~/backups/2026-11-09-images-and-captures/factory-dumps/part-boot.bin` |
| its size | 16 777 216 B = 32768 sectors = **exactly** the `boot` partition |
| its sha256 | `05b4e7aa9179f1bc80cc4f3b7db8d3ca2544d003c23d698f9b9ca17c74f64cee` (the dump's own `SHA256SUMS.txt`) |
| what it is | an **Android boot image** (`ANDROID!`), page size 16 KiB |
| the kernel | 5 339 176 B at **`0x60408000`** — the parameter block's own `KERNEL_IMG` |
| the ramdisk | 669 120 B at **`0x62000000`** — where the kernel's cmdline expects the initrd (`initrd=0x62000000,0x800000`) |
| the kernel's header | the Rockchip kernel-image magic `0xd3f021e3` (what the magic *means* is `UNKNOWN`) |
| the ramdisk's format | gzip → cpio-newc, 1 075 200 B unpacked |

Every one of those numbers is what the **loader** reads, not what we would
like it to read: the container's own rules were confirmed against the factory's
own image (`E-235`), the header's fields were read out of the dump (`E-228`),
and the address pair is the device's own parameter block (`E-023`).

There are **two more copies** of the same bytes, byte for byte: the factory
update package's own `boot.img` entry, and the device read of 2026-11-04
(`research/device/rkflashtool/part-boot-head.bin`).

## 2. The write is a **prefix**, and only 393 216 bytes

The project's containers were **768 sectors** long and the loader writes them
from the partition's first sector — so the factory's bytes that were
destroyed are the **first `0x60000` bytes** of the partition, and nothing
else: the tail of the factory's kernel (`0x60000`…`0x51b827`) and its **whole
ramdisk** (`0x51c000`…`0x5bffff`) were never written.

⇒ **the restore is 24 blocks of 16 KiB — the factory's own first `0x60000`
bytes** — not the whole 16 MiB. The payload:

| | |
|---|---|
| the file | `~/backups/2026-11-12-factory-restore/payload.bin` |
| its size | 393 216 B = **768 sectors** = 24 blocks of 16 KiB |
| its sha256 | `22e6de2f13be6fb48b04172547c08db6b075125e718f89de0d9ce0d084a4b890` |
| its content | the factory's partition, byte for byte, from its first byte |

**One caveat, measured:** the board's bytes at `0x58000`…`0x5ffff` were
already erased (`0xff`) **32 KiB beyond** our 704-sector images — the
mechanism of that over-write is `UNKNOWN` (`E-236`'s empty-page rules do not
describe it). ⇒ **the boundary is measured, not assumed**: before the write,
read the partition back and let the preflight find where the board differs
from the factory. If the difference reaches further than 768 sectors, the
payload must grow to cover it — and the preflight refuses a payload that
leaves a hole.

> **Correction, 2026-11-12 (after the write, `E-352`): the payload grew.**
> The 393 216 B (768 sectors) written above was the **rehearsal's** figure,
> cut from a **synthesised** board state. Against the **live** board the
> preflight refused it, for two reasons: the board differed from the factory
> in **4096** sectors while the payload covered 768 — a hole — and the
> loader's SHA-1 rule failed on the reconstructed container. ⇒ **`E-338`'s
> "a 393 216-byte prefix is enough" is wrong against the live board.**
>
> What was actually written was the factory's own first **2 MiB** (4096
> sectors, 128 blocks of 16 KiB), sha256
> `759b4e5eec3447e98b9745d276796e2f5d65976bddd563ed450dfc490015656f`, archived
> at `~/backups/2026-11-12-nand-boot-before-restore/factory-boot-2mib.bin`.
> The board's difference was **inside the first 2 MiB** — it was our own
> earlier image — so the tail was already the factory's and the payload had
> to reach exactly that far. The whole 16 MiB partition (sha256
> `05b4e7aa…4cee`, the factory dump's own hash) passed the same questions and
> would have done; the prefix was chosen because it writes eight times fewer
> bytes.

## 3. Why this is the route to a picture

The factory image carries the factory's **own** panel calibration, so the
board needs nothing we could not measure yet:

* the loader stages the **E-Ink waveform** into `0x6be00000` from the NAND's
  **OTP/SysData blocks `0x7FE`/`0x7FF`** — not from the `boot` partition
  (`E-209`, `E-213`). Those blocks were never touched, so the loader stages
  **the same waveform** it staged on 2026-11-09.
* the loader builds the **ATAG** from the parameter block on this path (the
  exec path does not — `E-222`), so the factory's cmdline, its `initrd=` and
  its `mtdparts` come back with it.
* on 2026-11-09 this exact state booted: `wav_addr = 6be00000`,
  `wav = 9714`, `837315 Starting kernel...@0x60408000`, and the factory's own
  Linux came up (`E-225`). Its E-Ink **did light**: the board's library screen
  — «Открытая книга», «Добавлено», the bottom bar «Книги / Блокнот / Фото» —
  was photographed on 2026-11-10 and is in the repository as
  `research/device/panel/photo1-library-screen.jpg` (`CORROBORATED`: the panel
  holds the last frame, so the photograph is consistent with that boot; which
  boot drew it is `UNKNOWN`).

⇒ **writing the factory's bytes back reproduces the 2026-11-09 boot**: the
same `boot` partition, the same `kernel` partition, the same OTP waveform,
the same parameter block. Nothing else on the board was ever touched — the
writes went into `boot` and nowhere else.

**And the book cannot be bricked by it.** The `recovery` partition holds a
complete factory image (`E-233`), and the loader falls back to it when the
image in `boot` is refused: a rejected image means **the book boots the
factory reader**, not a dead board.

## 4. What it costs, said out loud

Writing this back **removes the project's own image from the board** (the
board holds **board10b** today, sha `4e47e83f…c05c0`; images 13 and 14 were
approved but **never written**). The project's images stay in the archive, and
putting one back is one more write with its own approval — the approval is
bound to a sha (`E-271`), so it is a decision, not an accident.

> **Correction, 2026-11-12 (`E-352`): the write happened.** The board no
> longer holds **board10b** — it holds **the factory's own image**, and it
> booted it. Images 13 and 14 are still approved and still **not written**,
> and their archives are unchanged, so putting one of them back is still one
> more write — now one the agent approves itself, under the standing
> authorisation (`research/device/write-authorisation.json`).

Nothing else changes: `system`, `userdata`, `user` (the books), `recovery`,
`backup` and the parameter block are **not** touched by this write. The
factory Android will of course write to `userdata` and `cache` — that is the
device doing its own ordinary work.

**One thing to expect — and it is no longer the thing this section used to
say.** The old wording was: *"the library may come up empty; the reader's data
lives in `userdata`, and we have never read that partition"*. That was an
inference, and it was **wrong**: a missing **dump** is not a missing
**partition**. The factory's own `/init` mounts `mtd@userdata` at `/data`
(read-write), and every write this project ever made named `boot` and
nothing else — so `userdata` was never touched and holds whatever the device
already had. The same is true of the FAT partition `user` (the books may be
there: which of the two the reader uses is `UNKNOWN` — the reader's app is in
`/system` and was not analysed). **⇒ nothing is lost by this write; the
library is the device's own.** See §7.

## 5. The rehearsal (2026-11-12, offline)

The whole chain, minus the device, was run on this machine:

* the payload was cut from the factory's dump (24 blocks);
* **a synthetic board state** was built — the project's own image in the
  first 768 sectors over the factory's tail. **It is a model, not the board:
  the board's real bytes were never read back after the last write** (an
  audit of 2026-11-12 confirmed that no post-write read-back of the board
  exists in the archive). ⇒ the question *"does the payload cover every
  sector where the board differs from the factory?"* **cannot be settled
  offline** — it is **measured** at the visit, by the preflight against a
  fresh read-back, and the preflight now **refuses to pass without one**;
* `scripts/factory-boot-preflight.py` was run against both:

```
pass: the payload is the factory's own bytes (393216 B, from the start)
pass: the payload is a whole number of 16 KiB blocks (24)
pass: the factory's dump is an Android boot image
pass: the kernel lands at the parameter block's own address: 0x60408000
pass: the ramdisk lands where the cmdline expects it: 0x62000000
pass: the payload covers the board's difference: sectors 0..767
pass: the loader's own 9 rules accept the result
```

**The last line is the one that matters**: the reconstructed container passes
the **loader's own rules** (`scripts/make-boot-image.py`), including the
**SHA-1** the loader computes over the kernel, the ramdisk and the header's
eleven words and compares with the image's `id` (`E-235`). If that digest did
not match, the loader would print `SHA ERROR!` and refuse to boot. ⇒ **the
loader will take the result of this write.**

**And the factory's own image passes those same rules.** The two containers
split out of the factory package by `tools/firmware-extract/extract-boot-images.py`
were run through the *same* judge on 2026-11-12: magic, address window, page
size, placement, and the SHA-1 over the kernel, the ramdisk and the header
words — which reproduced both stored digests byte for byte. The factory
kernel's SHA-256 is also the one `tools/kernel-recover/recover_factory_kernel.py`
recorded earlier by a different route (`E-144`, `E-159`). ⇒ **the bytes we
would write back are exactly the image the loader validates**, and both
images meet the same judge. The check is a rule, not a one-off:
`scripts/check-factory-boot-images.py` runs in the gate and refuses a changed
digest, a changed stored `id`, a note that stops naming a digest, and an
evidence index that never recorded the kernel (`E-339`).

## 6. The sequence

**The write is the agent's — since 2026-11-12.** The project never puts `w`
into a script (`AGENTS.md`, rule 19.1): the verb stays a deliberate command.
What changed on 2026-11-12 is **who approves it** — the owner lifted the
owner-gate (*«Отмени правило о том что запись и её одобрение доступно только
мне, делай сам автоматически»*), and the standing authorisation is now a file:
`research/device/write-authorisation.json` (the owner's words, the day, the
scope, and the four conditions the write rests on). ⇒ the agent's approval is
accepted **only** when the register entry carries that authorisation and the
approval is bound to the exact sha256 (`E-271`), and the register's entry for
tonight's restore is `factory-restore-boot-2mib`
(`research/device/prepared-images.json`). Everything else is the project's.

```bash
cd /Volumes/Netac_SSD/ai-workstation/Projects/texet-tb176fl

# 0. The book has to be in loader mode: hold HOME, then press RESET (or
#    POWER) — a power peak while HOME is held (E-251). The watcher
#    (scripts/rkflashtool-watch.sh) waits for the device.

# 1. Read the partition back — 11 776 sectors cover the whole factory image,
#    and the first 2 MiB already show where the board differs from it.
rkflashtool r 0x8000 11776 > /tmp/tb176/boot-now.bin

# 1b. Ask the **board** where its partitions are. The parameter block can be
#     read two ways, both read-only: `rkflashtool p` prints its **text**
#     (the tool checks the CRC itself and refuses with "bad CRC!"), and
#     `rkflashtool r 0 1` writes the **whole 16 KiB block** — the magic
#     `PARM`, the length, the text and the CRC over it (the Rockchip
#     `rkcrc32`, `E-228`). The second form lets the script check the CRC
#     itself, so it is the one to take. The board's map must agree with the
#     repository's about `boot` and `recovery`, and its KERNEL_IMG and
#     initrd= addresses must be the ones the container uses.
rkflashtool r 0 1 > /tmp/tb176/parameter-block.bin
python3 scripts/check-board-partitions.py --block /tmp/tb176/parameter-block.bin

# 1c. Read the **recovery** partition and ask the loader's own rules what it
#     makes of it. The safety net (E-233) is "a refused image degrades to
#     recovery" — and that net has never fired on this board, so its own
#     image is UNKNOWN until it is read. 32768 sectors at 0x10000.
rkflashtool r 0x10000 32768 > /tmp/tb176/recovery-now.bin
python3 scripts/make-boot-image.py --verify /tmp/tb176/recovery-now.bin
#     ⇒ the loader's SHA-1 must match the id the container stores. If it does
#     not, say so and stop: the net is not armed.

# 2. Back up what is on the board **now**, with its hash.
python3 scripts/nand-partition-backup.py --offset-sector 0x8000 \
    --size-sectors 32768 --out ~/backups/2026-11-12-nand-boot-before-restore

# 3. Preflight: the payload against the factory, the board's bytes against
#    the factory, and the result against the loader's own rules. The
#    read-back is **required** — without it the coverage question has no
#    answer, and the preflight says so instead of passing.
#
#    The payload below is the one that was written on 2026-11-12: the
#    factory's own first 2 MiB (the rehearsal's 393 216 B left a hole against
#    the live board — see §2's correction).
python3 scripts/factory-boot-preflight.py \
    --dump ~/backups/2026-11-09-images-and-captures/factory-dumps/part-boot.bin \
    --image ~/backups/2026-11-12-nand-boot-before-restore/factory-boot-2mib.bin \
    --readback /tmp/tb176/boot-now.bin \
    --expect-sha256 759b4e5eec3447e98b9745d276796e2f5d65976bddd563ed450dfc490015656f

# 4. The write — the agent's verb, on the agent's command, under the
#    standing authorisation of 2026-11-12 (the register's entry:
#    `factory-restore-boot-2mib`).
rkflashtool w boot < ~/backups/2026-11-12-nand-boot-before-restore/factory-boot-2mib.bin

# 5. Read the **whole** partition back, and ask the loader's own rules
#    whether the bytes that are now on the board are ones it will take.
#    The digest covers the kernel and the ramdisk, which reach past the
#    written range — so a read-back of the written range alone cannot
#    answer this. The partition's sha256 must be the factory dump's
#    (05b4e7aa…4f64cee) or its erased-pages form (f88d06cc…d7c9ef).
rkflashtool r 0x8000 32768 > /tmp/tb176/boot-whole.bin
python3 scripts/boot-readback-verify.py \
    --image ~/backups/2026-11-12-factory-restore/payload.bin \
    --readback /tmp/tb176/boot-whole.bin --loader-digest
shasum -a 256 /tmp/tb176/boot-whole.bin

# 6. Power cycle, and watch: the factory's own console, and the glass.
bash scripts/session-after-write.sh \
    --image ~/backups/2026-11-12-factory-restore/payload.bin --sectors 768 \
    --whole-partition --capture 300 --plan
```

### The rule that guards the write

`scripts/factory-boot-preflight.py` asks four questions and refuses what it
must refuse:

1. is the payload a **byte-exact prefix** of the factory's partition?
2. is its length a whole number of the loader's **16 KiB blocks**? A partial
   last block would keep the board's previous tail of that block (`E-236`).
3. does it **cover** every sector where the board differs from the factory?
4. will the **loader accept the result**? (the rules of §5.)

Its self-test proves the refusals: a payload that is not the factory's bytes,
a payload that ends inside a block, and a payload that leaves a hole are each
rejected; the factory's own prefix is accepted; and the loader's rules are
shown to catch a corrupted kernel.

**⇒ this road has its own gate, on purpose.** The register of prepared images
(`research/device/prepared-images.json`) indexes the **project's own** images,
and the write's own preflight refuses anything that is not in it with the
owner's approval bound to its hash (`scripts/board-write-preflight.py`,
`E-343`). The restore writes the **factory's own bytes** — no image of ours
is involved — so it is judged by this preflight and not by that register. The
two gates do not overlap, and neither of them is a substitute for the other.

> **Correction, 2026-11-12 (`E-352`): the restore is in the register too.**
> The paragraph above says the two gates do not overlap. That was true when
> it was written — and the *hash* still had to be bound somewhere, because on
> the night the payload's hash was **passed on the command line** and nothing
> in the repository said which file it was. ⇒ the restore's payload is now
> registered (`factory-restore-boot-2mib`, sha256 `759b4e5e…5656f`), with the
> agent's approval under the standing authorisation of 2026-11-12, the backup
> taken before the write and the read-back after it — and
> `scripts/board-write-preflight.py --verify-written` reads that record back
> and says the write is on record and verified. The **factory's** questions
> (is the payload a prefix of the factory's own bytes? does it cover every
> sector where the board differs?) are still this preflight's alone: they are
> questions about the board's bytes, and no register can answer them.

## 7. What you should see — and where the library comes from

The restore writes **only** the `boot` partition: 393 216 B at sectors
`0x8000`…`0x82ff`. Everything else on the chip is **the device's own**, and
the factory reader reads exactly that:

| the factory reader needs | it lives in | we touched it? |
|---|---|---|
| its kernel and ramdisk | `boot` — the first `0x60000` B (**the first 2 MiB in fact** — the write grew, see §2's correction) | **yes — this is the write** |
| its applications | `/system` → `mtd@system` | no |
| **its library** | `/data` → `mtd@userdata` (the index and the settings); the **files** may be on the FAT `user` partition | **no** |
| its cache | `/cache` → `mtd@cache` | no |
| the panel's waveform | the NAND's OTP/SysData blocks `0x7FE`/`0x7FF` | no (`E-209`, `E-213`) |

The mounts are the factory's own, read out of its `/init` — the ramdisk
inside the `boot` image, unpacked from the package:
`mount ext3 mtd@system /system wait ro`, `mount ext3 mtd@userdata /data
wait nosuid nodev noatime nodiratime`, `mount ext3 mtd@cache /cache wait …`,
with `ANDROID_DATA=/data` (`init.rc`). **Which** of `userdata` and the FAT
`user` partition holds the books themselves is `UNKNOWN` — the reader's
application is in `/system` and was not analysed — and it does not matter
here: **both** are untouched.

**⇒ the library is the device's, not the dump's.** The missing `userdata`
dump on this machine is **not** a missing library: every write this project
ever made went to `boot` — the records in `docs/flashing/` name
`rkflashtool w boot` and nothing else — so whatever the device holds is
still there, and the factory reader will mount it and show it. *(This
corrects an earlier worry of 2026-11-12, that "the library may come empty
because the `userdata` dump is missing": the dump was never needed.
`CORROBORATED` — the factory's own mount table plus the recorded write
targets.)*

**⇒ what to expect on the glass:** the factory's own interface — the library
screen with the bottom bar «Книги / Блокнот / Фото», the same one
photographed on 2026-11-10
(`research/device/panel/photo1-library-screen.jpg`, `CORROBORATED`). How
much the library holds beyond the factory's own placeholder entry is
`UNKNOWN` until the screen is photographed.

## 8. If the picture does not come

Then the factory path is measured and the answer is on the console: the
factory's own panel driver prints what it does (`/dev/ebc`, the waveform, the
mode), and that capture is worth more than the picture — it is the factory's
own behaviour, on this board, with this panel.

**Note:** `E-222` already killed the RAM-boot route (the loader's exec-SDRAM
is a stub and never jumps), so "run our kernel from RAM" is **not** an
alternative; the partition write is the only road to a kernel of ours on the
board, and the factory's bytes are the only road to the factory's reader.

## 9. Record

* the artefacts: `~/backups/2026-11-09-images-and-captures/factory-dumps/part-boot.bin`
  (sha256 `05b4e7aa…4f64cee`), read from the board on 2026-11-09; the
  **pre-write backup** of the partition, `~/backups/2026-11-12-nand-boot-before-restore/sector8000-8000-part.bin`
  (sha256 `1c7d2417…9134f`, 16 MiB); and the **payload that was written**,
  `~/backups/2026-11-12-nand-boot-before-restore/factory-boot-2mib.bin`
  (sha256 `759b4e5e…5656f`, 2 MiB) — the archive's `SHA256SUMS.txt` carries
  both. *(The rehearsal's 393 216 B payload, `~/backups/2026-11-12-factory-restore/payload.bin`,
  sha256 `22e6de2f…4b890`, was **not** written: against the live board it left
  a hole — see §2's correction.)*
* the register's entry: `factory-restore-boot-2mib` in
  `research/device/prepared-images.json` — the payload's hash, the backup, the
  preflight's result, the read-back's result and the loader's digest;
* the preflight: `scripts/factory-boot-preflight.py`; the write's own:
  `scripts/board-write-preflight.py` (`--self-test`, `--verify-written`);
* the standing authorisation: `research/device/write-authorisation.json`;
* the evidence: `E-352`, `E-338`, `E-340`, `E-228`, `E-235`, `E-225`, `E-233`, `E-209`, `E-213`,
  `E-222`, `E-023`, `E-251`, `E-271`, `E-236`;
* **the state on 2026-11-12, after the write:** the board holds **the
  factory's own image** (the read-back sha256 `a36f4f98…7084f`, the loader's
  own digest over the board's bytes `1c58b3d5…21bf8a68` — the one the
  container stores, and all nine of the loader's rules accept it), and it
  booted the factory's own stack; the project's own images (№13, №14) were
  approved but **not written**, and their archives are unchanged.
