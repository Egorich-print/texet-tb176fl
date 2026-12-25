# Recovery plan — TB-176FL

> **Start here — this is where the project stands (2026-11-10, 13:15).** The
> **fifth** image is written, verified and it **boots**: the handover is
> delivered exactly, the twelve milestones complete, `TB176FL_BOOT_OK`
> (`E-277`). Its **VCOM probe failed** on the I²C bus — the kernel never
> muxed the I²C1 pads, which the factory does (`E-278`) — so there was no
> rail and nothing to measure. The **sixth** image muxed them, and the bus
> still timed out: the driver was waiting for the wrong **event bit**
> (`E-279`). The **seventh** image is another **probe**: with the wait fixed
> and a failure report that speaks in short lines. Its procedure is in the
> section **The seventh image** below; everything below that section is
> history and background.
>
> 1. **Bring the loader back** (the owner's hands, about half a minute): hold
>    **POWER** until the book is off, disconnect the micro-USB, hold **HOME**
>    («вход в главное меню»), plug the micro-USB **straight into the Mac, no
>    hub**, and keep holding HOME until `0x2207:0x290a` appears in the USB
>    tree. The UART capture is already running and records the boot.
> 2. **Back up** the 704 sectors the seventh image will occupy (`0x8000`…),
>    then run the preflight — it only reads, it never writes.
> 3. **Write** the archived seventh image and read it back page-wise. The file
>    is `~/backups/2026-11-10-board7-i2c-event/our-boot.bin`, sha256
>    `6b6377c5…01fa`, 360 448 B = **704 sectors**. The write itself is
>    owner-approved separately.
>
> **The book is not a brick.** When the `boot` partition cannot be loaded, the
> loader loads the factory image from the `recovery` partition on its own
> (`E-233`), so a rejected image means "the book boots the factory's Android",
> not a dead device.

## Strategy: RAM-only first

*(Historical. The RAM-only route was tried on 2026-11-09 and **does not
boot**: the loader's `EXECUTESDRAM` arm parks the two addresses and returns
without jumping (`E-222`). The flash write is the only route — which is why
the image's layout is checked by the tools rather than by the board.)*

Prefer non-destructive steps before any flash write:
1. Connect UART (ttyS1, 115200 8N1). TX = GPIO2a5 (`uart1sout`),
   RX = GPIO2a4 (`uart1sin`). Capture boot log. Confirm partition layout via
   `/proc/mtd`, `cat /proc/cmdline`, `dmesg`.
2. Use `rkdeveloptool ldr <loader>` to load the USB plug into RAM only — boots loader, no flash write. Collect device info, chip ID, flash size.
3. Optionally `rkdeveloptool rd` to read sectors / download partitions to host for backup (no writes).
4. Only if backup images captured and verified: consider `up`/flash commands — each is **DESTRUCTIVE / NOT VERIFIED ON DEVICE**, requires explicit human approval. The destructive verb set (`w`,`j`,`P`,`e`,`M`,`B`,`b`) is defined once in `FLASHING-ROUTES.md` (canonical table); none of them is ever run here.

## Brick scenarios
- Corrupt kernel/boot: boot into recovery partition; UART shows init failure → reflash kernel via LOADER/MASKROM path (official).
- Corrupt IDB/loader: device in MASKROM; the vendor reflash is
  "LOADER → Erase IDB → MASKROM → Upgrade" — **vendor-only, DO NOT RUN in
  this project** (see `FLASHING-ROUTES.md` Route A).
- Total brick: MASKROM; full reflash with factory .img.

## Evidence checklist (live device)
- UART boot log, `cat /proc/mtd`, `cat /proc/cmdline`, `dmesg`, `ls /dev/block`, flash chip ID (rkdeveloptool), bad-block count, sha256 of read-back partitions.

---

## Recovering a wedged loader (2026-11-09)

**Symptom.** The Rockchip device still enumerates (`2207:290a`), but
`rkflashtool v` times out (`rc=124`) and the loader answers nothing else.
**Cause:** an oversized or interrupted loader read — `m` accepts **only a
512-byte** read, and 1024/2048-byte reads hang the loader (`E-208`).

**There is no software way out of that state.** The loader is wedged, so
Android is not running, so `reboot bootloader` (`E-205`) is unavailable — the
only recovery is a **power cycle of the book**. (This is why every loader read
in this project is a separate short invocation, and why a long transfer is
never interrupted.)

### The automated option: a 5 V relay on the power button

A Tongling **JQC-3FF-S-Z** relay turns the power cycle into a software step.
The wiring that works:

| | |
|---|---|
| Coil | `S` / `+` / `-`: `+` from the CH341A adapter's **5 V** pin (the Mac's USB powers it), `-` to GND |
| Coil drive | **through a transistor** (S8050 / 2N2222 / 2N7002) — the CH340's I/O drives ~10 mA, the coil wants **70–90 mA**. Never connect the coil straight to an adapter pin |
| Flyback | a **diode across the coil** (1N4148 or 1N4007, cathode to `+`) — without it the back-EMF spikes back into the adapter |
| Control signal | the adapter's **DTR** line (the console uses TX/RX, so DTR/RTS are free) → 1–4.7 kΩ to the transistor's base. `termios` can toggle DTR without any new driver; a CH341A **GPIO** works too, if the module breaks the pins out |
| Contacts | **COM + NO** across the **power button's two pads** — closing the contact *is* a button press. (COM + NC would be closed while idle, i.e. a permanently held button) |
| Cycle | close for ~15 s (the factory's "hold to power off" → forced off), release ~3 s, close ~1 s (power on) |

**Why the button and not the battery.** Cutting the battery lead would work
mechanically, but it can cut power while the kernel is writing to NAND — and
that is the one thing this project must never do. The **loader** never
writes, so a forced power-off *while the loader is wedged* is safe; a forced
power-off while Android is running is not. The relay contacts (10 A) are
far above the button's current, and the coil at 5 V draws ~90 mA from the
Mac's USB — well inside the budget.

**The tool that drives it: `scripts/relay-power-cycle.py`.**

```sh
scripts/relay-power-cycle.py --probe          # the line's state, and nothing else
scripts/relay-power-cycle.py --dry-run        # the gesture, printed and not performed
scripts/relay-power-cycle.py --wait-usb 30    # do it, and wait for the board
```

It opens the adapter, **releases DTR and RTS**, performs the three steps
(hold 15 s → release 3 s → press 1 s), releases again and reports whether a
Rockchip device appeared on the USB bus. `--invert` flips the polarity for a
transistor wired the other way round.

**⇒ one measured fact makes the wiring safe: macOS asserts DTR and RTS when
the port is opened** (`E-301`). With the relay on DTR, that means *every*
console capture would hold the power button down for its whole run — and the
factory's own "hold to power off" is ~15 s, so a 240-second capture would
force the book off in the middle of it. **Every script that opens the
console port therefore releases the two lines right after the open**
(`scripts/console_lines.py`), and the console's data path — TX and RX — is
untouched by it. The relay's own script runs **alone**: the DTR line belongs
to the adapter, not to a file descriptor, so a capture running at the same
time would fight it over the same line.

**Caveat.** This is the owner's hardware and their call: the relay is
**optional**, and every loader question so far was answered without it.

---

## Replacing the bootable image — backup, write, verify, restore (2026-11-09)

This is the procedure for the route the evidence points at. The loader's
flash-boot path resolves partitions **by name** out of the parameter block's
`mtdparts=` line and tries **`boot` first**, **`recovery`** second, and then
always `kernel` (`E-230`). On this device `boot` holds an `"ANDROID!"` boot
container whose header says where everything goes, the loader **verifies the
container with a SHA-1 over its own bytes**, and it jumps to
`kernel_addr = 0x60408000` — the same address the RAM boot used. The partition
named `kernel` holds **no image this loader can use** (its first word matches
none of the accepted magics), so it is **not** the target. **Every step below
needs an approval — `w` is on the project's always-forbidden list
(`AGENTS.md`), so the write itself is never a script's unattended action.
*(Corrected 2026-11-12, `E-352`: the approval is no longer the owner's alone —
the write and its per-image approval are the **agent's**, under the standing
authorisation in `research/device/write-authorisation.json`.)*

### The tool's units, first

`rkflashtool`'s flash verbs count **512-byte sectors on both axes**
(`E-226`): `RKFT_BLOCKSIZE` is `0x4000`, `RKFT_OFF_INCR` is
`RKFT_BLOCKSIZE >> 9` = 32, and one iteration moves one 16 KiB block. The
`r` / `w` / `e` verbs also accept a **partition name** as their single
argument. `w` takes its payload on **stdin**, in 16 KiB blocks.

| partition | byte offset | sector offset | size (sectors) |
|---|---|---|---|
| `misc` | `0x400000` | `0x2000` | `0x2000` (4 MiB) |
| `kernel` | `0x800000` | `0x4000` | `0x4000` (8 MiB) |
| `boot` | `0x1000000` | `0x8000` | `0x8000` (16 MiB) |
| `recovery` | `0x2000000` | `0x10000` | `0x8000` (16 MiB) |

### 1. Backup (read-only, mandatory, before anything else)

```sh
# the exact range the image will occupy — a short read, the least risk (E-206)
scripts/nand-partition-backup.py --offset-sector 0x8000 --size-sectors 608

# the fallback image, and the partitions this write does not touch
scripts/nand-partition-backup.py --partition recovery
scripts/nand-partition-backup.py --partition kernel
```

The script reads through `rkflashtool`, refuses a read that looks like the
byte-offset trap, and writes the dump **plus a SHA-256 manifest**.

* Because `w` never erases (`E-236`), the `boot` backup only has to cover the
  range the image will occupy — the first 608 sectors today. That is why the
  short read above is the one that matters; `--partition boot` (the whole
  16 MiB) is the belt-and-braces version, and it is a longer transfer.
* **Never kill a loader read.** An interrupted read wedges the loader's USB
  stack (`E-206`); the only recovery is a power cycle. Give the read a
  timeout far larger than it needs, and prefer short chunks: a read that
  streams gigabytes eventually stalls (`E-206`).
* The backup, its SHA-256 and the manifest go into `~/backups/<date>-<slug>/`
  before the write — the same order as every other change in this project.

### 2. Build the image (on the host)

```sh
python3 scripts/ram-boot-image.py \
    firmware/kernel/target/armv7a-none-eabihf/release/tb176fl-kernel \
    --out /tmp/ram-boot/tb176fl-kernel.bin
python3 scripts/make-boot-image.py \
    --kernel /tmp/ram-boot/tb176fl-kernel.bin \
    --out /tmp/ram-boot/our-boot.bin
python3 scripts/make-boot-image.py --verify /tmp/ram-boot/our-boot.bin
```

The container is the one the loader understands: `"ANDROID!"` at 0,
`kernel_size`/`kernel_addr = 0x60408000`, `ramdisk_addr = 0x62000000`,
`tags_addr = 0x60088000`, `page_size = 0x4000`, the **raw ARM kernel** at
offset `0x4000` and the ramdisk after the kernel's *pages* (`E-228`,
`E-230`). **The SHA-1 in `id[0..20]` is not decoration** — the loader
computes it over the kernel bytes, the ramdisk bytes and eleven header words,
compares it with the stored value and refuses the image with `SHA ERROR!` on a
mismatch (`E-230`). `scripts/make-boot-image.py` computes it, and the
round-trip check — rebuilding the factory container from its own payload and
getting the factory's digest back byte for byte — is the proof that the recipe
is right.

Two things to decide before building:

* **the ramdisk.** `ramdisk_size = 0` is accepted, but the loader still writes
  one 512-byte sector to `ramdisk_addr` (`E-231`). Keeping the factory
  ramdisk is the safe choice; dropping it frees `0x62000000..0x627fffff`, but
  then the command line's `initrd=` should go too and the SHA-1 must be
  recomputed.
* **`ramdisk_addr`** must lie in `0x60000000..0xa0000000` and outside
  `0x60e00000..0x60ffffff`, or the loader prints `Load failed!` (`E-231`).

**Pre-flight.** `--verify` applies the **loader's own rules** to the image —
the accepted magic, the address window, the 16 KiB page, the payload
placement, the SHA-1 and the twelve zero bytes after it — and exits non-zero
if any of them fails. A container that passes it on the host is one the
loader will accept; a container that does not should never reach the device.

```sh
python3 scripts/make-boot-image.py --verify /tmp/ram-boot/our-boot.bin
# every line must read PASS; the exit code is 0 only then
```

### 3. Write (destructive, owner-approved)

```sh
rkflashtool w boot < /tmp/ram-boot/our-boot.bin
```

* **EOF is not an erase boundary.** The host issues WRITELBA, not an
  explicit erase (E-236), but FlashBoot may erase a translated block before
  programming its pages. v20 and v101 changed bytes past EOF. See
  [archive comparison](../../reports/oem-full-20261220/tails.md) and
  [loader analysis](../../reports/oem-full-20261220/rockusb.md).
* Require a fresh full 16 MiB boot backup and full read-back, checked with
  `--boot-before` against that backup. On any mismatch stay in loader.
  Historical partial backup and rollback recipes are not current approvals.
* The payload should be a whole number of 16 KiB blocks: the writer sends a
  full block per iteration, so a trailing partial block would be padded with
  the previous block's stale bytes. Our image is 311 296 B = **19 blocks
  exactly** (`E-236`), so the last block is whole.
* The tool **never checks the device's status byte** (`E-226`): "… Done!"
  means nothing. Success is decided by the read-back, not by the tool.

### 4. Verify (read-back)

```sh
# exactly the range the write covered: boot starts at sector 0x8000 and our
# image is 311 296 B = 608 sectors
rkflashtool r 0x8000 608 > boot-after.bin
python3 scripts/boot-readback-verify.py --image /tmp/ram-boot/our-boot.bin \
    --readback boot-after.bin
```

**The two hashes are not supposed to be equal** (`E-238`). The writer does
not program pages that are entirely zero: it leaves them erased, so the
read-back is the image **with every all-zero 4 KiB page replaced by
`0xFF`**. In our image that is exactly one run — the padding between the
container's header and its kernel, `0x1000..0x3FFF` — 12 288 bytes. The
header and the whole kernel payload are byte-identical.

**One exception, measured on the two writes this project has done
(`E-263`):** an all-zero page **at the very end** of the transfer comes back
as `0x00`, not erased. The third write's last page — the padding before the
ramdisk, `0x4F000..0x50000` — was programmed with zeros, and the "expected
read-back" the plan quoted for that write (`3ed6d789…`, every empty page
erased) is a hash **the device never returned**. The rule is therefore not
"erase every empty page" but "every byte the image carries must be on the
device, and a page the image does not carry must be uniform".

`scripts/boot-readback-verify.py` checks exactly that, **page by page**:

* a page that is all-zero in the image must come back **uniformly** erased
  (`0xFF`) or **uniformly** zero (`0x00`) — a mixed page is a partially
  programmed page and fails;
* every page that carries content must match the image **byte for byte** —
  which is what catches the writer's documented short-read hazard
  (`research/boot/tools/RKFLASHTOOL-VERBS.md` §6.3), where the tail of the
  last block carries the previous block's stale bytes.

The tool prints both candidate hashes (every empty page erased, every empty
page kept as zero) before the write, so the expected read-back is recorded
in the plan instead of guessed afterwards. Its own regression test is in the
gate: `scripts/tests/test-boot-readback.py`.

Reading the whole partition instead (`rkflashtool r boot`) is allowed but
slower, and it says no more about the image than the range does.

Then power-cycle the book and watch the UART: our kernel's first line is
`TB176FL-HANDOVER r0=… r1=… r2=…` (`firmware/kernel/src/main.rs`), which is
the handover contract the flash path delivers — `r0 = 0`, `r1 = 2929`,
`r2 = 0x60000800` (`E-227`).

### 5. Restore, if the book does not come back

The loader lives in its own flash area and reads the image out of NAND, so a
bad image does **not** brick the loader: the book still enumerates in loader
mode, and the backup goes straight back.

```sh
rkflashtool w boot < boot-part.bin      # the byte-exact backup of that range
```

The backup covers exactly the range the write covered, so putting it back
restores the partition — the rest of the partition was never touched
(`E-236`). The one difference from the backup's own bytes is the same one
the write had: the writer skips empty pages, so the padding comes back as
`0xFF` rather than `0x00` (`E-238`). The loader never reads that padding
and the image's SHA-1 never covers it, so the restored container is
equivalent to the factory's — but it is not byte-identical to the backup
file, and that is the expected result, not a defect.

Getting the book back into loader mode is the owner's one physical step
(hold "enter main menu" and plug USB — `research/device/BRING-UP-RUNBOOK.md`
route A). **There is a second line of defence, and it is the loader's own:**
when the `boot` partition cannot be loaded — a bad magic, a SHA-1 mismatch —
the loader returns an error, sets the recover flag and loads the **`recovery`**
partition, which holds the factory image (`E-233`). **A rejected image means
"the book boots Android from `recovery`", not a brick.** The byte-exact
backup is still the right answer, and `recovery` is why the procedure backs
up both partitions.

**Do not** attempt "Erase IDB", MASKROM reflashing, or any vendor recovery
flow: those are outside this project (`FLASHING-ROUTES.md`).

## The second write: the board build with the vendor's own waveform (2026-11-09)

The procedure above was executed once, at 19:00, with the image that had **no
`ebc-window` feature**: 311 296 B = 19 blocks = 608 sectors, SHA-256
`68669b8c15ae9ff3e081c6f99e82fa6a8f03c3f3c73302a47e737e4f239f1fbb`. It
booted on the book (`E-237`).

The next image is the **board build that reads the vendor's own waveform** out
of the EBC window instead of the synthetic fallback table:

| | |
|---|---|
| container | `/tmp/ram-boot/our-boot-ebcw.bin` |
| size | 327 680 B = **20 blocks** = **640 sectors** |
| SHA-256 | `dd42cc964b287dace6b599a9b8a4249ad71b3cfdaa02b39cbeb229d9ffd73014` |
| SHA-1 (in `id[0..20]`) | `4bfad979539bb685d7741e6d51b9464a3554f481` |
| kernel payload | 299 200 B, SHA-256 `0b2fe072768fa098144a792e3c4f375c58c2146943734de259562a47c55ee1d5` |
| build | `--features rk2918,ebc-window,atag-block`, from commit `2f226e9` |

The build is deterministic: the same commit and the same feature set give the
same SHA-256, byte for byte. A different digest therefore means a different
input — not a different machine.

### One thing that must change: the backup range

**The backup taken before the first write does not cover this write.** It
covers 608 sectors (`0x8000..0x825F`); this image occupies 640
(`0x8000..0x827F`). The extra block, `0x8260..0x827F`, still holds factory
bytes — nothing of ours has ever been written there — but the restore path
needs them, so the backup has to be extended **before** the write:

```sh
# read-only; the book must be in loader mode
scripts/nand-partition-backup.py --offset-sector 0x8000 --size-sectors 640 \
    --out "$HOME/backups/2026-11-09-nand-boot-write-ebcw"

# the first 608 sectors must come back identical to the first backup
shasum -a 256 "$HOME/backups/2026-11-09-nand-boot-write-ebcw"/sector8000-280-part.bin
# expected: the first backup's digest for the first 608 sectors
#   2b61c9b672aaad0be34b7f94a888f408664f79f5aaa2e1b9dbcfd2aa05f02cff
```

Both reads are short (320 KiB and 311 KiB) and are the least risky form of
transfer; an interrupted loader read wedges the loader's USB stack (`E-206`),
so neither may be killed.

### Write and verify

```sh
rkflashtool w boot < /tmp/ram-boot/our-boot-ebcw.bin     # 20 blocks, 640 sectors
rkflashtool r 0x8000 640 > /tmp/ram-boot/boot-after-ebcw.bin
```

The read-back is compared against the image **modulo the empty-page rule**
(`E-238`): every all-zero 4 KiB page comes back as `0xFF`. This image has the
same single empty run as the last one (the container's padding between the
header and the kernel) plus whatever the larger payload leaves empty — the
check is a diff against the image with its zero pages replaced by `0xFF`, not
a hash equality.

### What the boot log must say

| line | expected | why |
|---|---|---|
| `TB176FL-HANDOVER r0=0x00000000 r1=0x00000b71 r2=0x60000800` | unchanged | the handover contract is the loader's (`E-227`) |
| `seq=factory` | unchanged | the 28 register writes are the factory's |
| `waveform=container` | **new** | the panel is driven with the container the loader staged in the window (`E-210`), not the synthetic table |
| `codes=…/10ph` | same count, different source | the vendor's own table also gives 10 phases at 22 °C (`E-211`), so `waveform=container` is the line that tells the two apart |
| `img=BAD` | **still expected** | the code buffer is still allocated on the heap at `0x6044f330`, and the frame-start rule needs bits 29 and 31 clear — the image address rule is still open work |

So this write proves one thing — **the panel's own waveform reaches the
driver** — and does not prove that the panel was refreshed: the EBC still
reads its frame from the mock HAL, and the frame address is still unusable.
The real panel path needs the register values, the bring-up sequence
(clocks, GRF mux, panel power) and the buffer address rule, each with its own
evidence.

## The third write: the board build with the real panel path (2026-11-09, 23:00)

The image below is the first one that drives the panel **over the real
registers** — the bring-up, the phase table in the EBC's own DSP RAM and the
frame itself (`E-246`) — and the first one that carries a **second way into
the loader**: the power key (`E-247`), so that after this write no further
physical step is needed.

| | |
|---|---|
| container | `/tmp/ram-boot/our-boot-hw2.bin` (copy: `~/backups/2026-11-09-images-and-captures/images/our-boot-hw2.bin`) |
| size | 327 680 B = **20 blocks** = **640 sectors** |
| SHA-256 | `8d34c64904a90488308a0763e9b36a814f6d049edfb26eed504ef8ebcab22b23` |
| expected read-back | `3ed6d789ba3dd19dd9fb7ec2a2675e0693d9eca4854c08567e9b101cd9d627fc` (the image with every all-zero 4 KiB page replaced by `0xFF`) |
| actual read-back | `065462e830037ccd5a1d5332909772c3019ce50f3110a9bf86c06fff79ca2dc2` |
| build | `--features rk2918,ebc-window,atag-block,panel-hw`, from commit `6f33b1d` |
| owner approval | 2026-11-09 22:45, for the hash above |

The two empty runs are the same ones as before — the container's padding
between the header and the kernel (`0x1000..0x4000`) and the padding before
the ramdisk (`0x4F000..0x50000`) — so the read-back is compared against the
image **modulo the empty-page rule** (`E-238`), not by hash equality.

**What the comparison actually showed (`E-263`).** The two hashes above are
**not** equal, and the difference is exactly **one 4 KiB page**: the
transfer's last page, `0x4F000..0x4FFFF`. The three empty pages inside the
transfer came back erased (`0xFF`) as the rule says; the **last** page came
back **programmed with zeros** instead — the loader treats the end of the
transfer differently. The `cmp` the plan used to print is therefore *not* a
pass/fail test, and the write was in fact confirmed by the strongest
evidence available: **the book booted this image and ran our kernel**
(`E-258`). The page-wise check that does hold — and that the fourth write
uses — is `scripts/boot-readback-verify.py`.

### The backup range

The second backup covered 640 sectors, so the range is unchanged — but the
**first** backup does not describe the flash any more: the 19:00 write put
our own first image there. The new backup's first 608 sectors must match the
**second** backup's, not the first one's.

```sh
scripts/nand-partition-backup.py --offset-sector 0x8000 --size-sectors 640 \
    --out "$HOME/backups/2026-11-09-nand-boot-write-hw2"
```

### Write and verify

```sh
rkflashtool w boot < ~/backups/2026-11-09-images-and-captures/images/our-boot-hw2.bin
rkflashtool r 0x8000 640 > /tmp/ram-boot/boot-after-hw2.bin
python3 scripts/boot-readback-verify.py \
    --image ~/backups/2026-11-09-images-and-captures/images/our-boot-hw2.bin \
    --readback /tmp/ram-boot/boot-after-hw2.bin
```

The `cmp` this section used to carry is replaced by the tool: the device's
read-back differs from the image in its empty pages, and the tool knows which
differences are allowed (`E-238`, `E-263`) and which are a failed write.

### What the boot log must say

| line | expected | why |
|---|---|---|
| `TB176FL-HANDOVER r0=0x00000000 r1=0x00000b71 r2=0x60000800` | unchanged | the handover contract is the loader's (`E-227`) |
| `panel-hw` lines | **new** | the bring-up, the staged phase chunks and the frame's registers, written to the chip (`E-246`) |
| `power-key: armed (gpio199=gpio6_a7, level 0x2003e050)` | **new** | the key's pin was seen released, so the key trigger is live (`E-247`) |
| `TB176FL_BOOT_OK` | unchanged | the twelve milestones still complete |

**This write is the first that can move the panel.** Everything before it
reached the driver; this one reaches the glass. If the panel does not move,
the address is the first suspect — and the frame's ending (the runtime count,
`E-245`) is the second.

### After this write, no hands

The image carries both triggers, so the next write needs neither the
unplug/plug dance nor the owner's hands:

```sh
# the book drops into the loader by itself:
scripts/uart-send.py 'reboot loader'                     # the console line
# or the owner holds the power key for a second
```

> **Correction, 2026-11-11.** The command above used to name the port
> literally — `printf 'reboot loader\n' > /dev/cu.wchusbserial10`. That number
> is **not stable**: macOS numbers the CH341A's device node by the order the
> adapters appeared, and the node was **`...110`** by 2026-11-11. A remembered
> port silently writes into nothing. Both console tools therefore **find** the
> port on every run (`scripts/console_lines.py`, `find_console_port`), and
> `--port` is only there for the rare case where the operator wants to pin it.

## The fourth write: the VCOM probe and a hand-over that works (2026-11-10)

The image below is the first one that **does not touch the glass**: the
VCOM voltage is still `UNKNOWN` (the project's own candidate is now
**1500 mV**, an unconfirmed default, `E-304`), and the project's own P1
forbids driving the panel with an unverified bias. It brings the **rail**
up alone, so the voltage can finally be measured — and it carries the fixed
loader hand-over, so **after this write the loader is reachable without the
owner's hands**.

*(The image itself carries the older candidate: the fourth, fifth, sixth and
seventh images were built before the change of 2026-11-11, and they hold
**4700 mV** — a voltage the panel cannot take (`E-304`). Their bytes do not
move.)*

| | |
|---|---|
| container | `~/backups/2026-11-10-images-and-captures/images/our-boot-probe.bin` |
| size | 344 064 B = **21 blocks** = **672 sectors** |
| SHA-256 | `19210a91155a63168004556c3421e686e04e39ef4f457cd134b7d8264f4e745e` |
| expected read-back | `652fb701c25f306c4245b2168e3003f5311af82e6cbf6d4cabafcbffac665027` (every empty page erased) — but the **page-wise** check decides, not a hash (`E-263`) |
| build | `--features rk2918,ebc-window,atag-block,panel-hw,vcom-probe`, from commit `ec07266` |
| owner approval | **given** 2026-11-10 ("Я одобряю") — the write was performed |
| outcome | the write and the read-back **succeeded** (byte for byte), the loader verified the image and jumped to `0x60408000` — and **the board said nothing**. The cause was the image's **link base**, not the hardware: this image was linked with the **QEMU** script, so its stack pointer was `0x0105D480` — outside DRAM (`E-266`, `research/boot/BOARD-LINK-BASE.md`). The book is wedged and needs the owner's cold start (below). |

### What this image does — and does not

* **The panel is not touched.** The `vcom-probe` mode *replaces* the panel
  drive: the rail comes up alone, the VCOM code is programmed, the chip is
  read back, the rail is held for the measurement window and taken down
  again. No power lines, no EBC write, no frame — the glass is not excited
  at all (`E-261`).
* **The hand-over works.** `reboot loader` (or the power key) now installs
  the factory's own reset stub in the always-on CPU SRAM and enters the
  factory's reset routine (`E-262`), so the next write needs neither the
  unplug/plug dance nor the owner's hands.

### The backup range

The image is 672 sectors, so the backup must cover 672 sectors from
`0x8000` — one block more than the last backup (640).

```sh
scripts/nand-partition-backup.py --offset-sector 0x8000 --size-sectors 672 \
    --out "$HOME/backups/2026-11-10-nand-boot-write-probe"
```

### Write and verify

```sh
rkflashtool w boot < ~/backups/2026-11-10-images-and-captures/images/our-boot-probe.bin
rkflashtool r 0x8000 672 > /tmp/ram-boot/boot-after-probe.bin
python3 scripts/boot-readback-verify.py \
    --image ~/backups/2026-11-10-images-and-captures/images/our-boot-probe.bin \
    --readback /tmp/ram-boot/boot-after-probe.bin
```

### What the boot log must say

| line | expected | why |
|---|---|---|
| `vcom-probe: rail up (ENABLE 0x20 → 0xAF)` | **new** | the rail came up (`E-261`) |
| `vcom-probe: chip id=0x1A` | **new** | the chip answered over `i2c-1` (`E-260`) |
| `vcom-probe: chip held code=0 (0 mV) before this kernel wrote anything` | **new** | what the chip held **before** this kernel wrote anything — `0` on a unit nobody programmed; the line carries whatever the chip answers (`E-304`) |
| `vcom-probe: keeping the chip's own code 150 (1500 mV) — it is inside the panel's range (−2.5 … −0.3 V), so it is the voltage this unit was told to use` | **new** | printed only when the held code is **inside** the panel's range: then the chip's own code is kept and the project's candidate is not written at all (`E-304`) |
| `vcom-probe: chip echoed vcom1=0x96 vcom2=0x40 → code=150` | **new** | the read-back proves the I²C path end to end |
| `vcom-probe: code=150 (1500 mV — the rail reads −1.500 V against GND, UNCONFIRMED) — rail up, measure now` | **new** | the line to measure against — the voltage is still unverified (`E-304`) |
| `vcom-probe: rail down` | **new** | the rail is taken down again |
| the `panel-hw` lines | **absent** | the probe replaces the panel drive — the glass is not excited |
| `TB176FL_BOOT_OK` | unchanged | the twelve milestones still complete |

And on `reboot loader`, the ten `loader-reboot:` lines of
`research/boot/LOADER-HANDOVER-FIX.md` §4 — the measurement that says
whether the factory's stub really landed in the SRAM.

## The fifth write: the same image, linked for the board (2026-11-10)

The fourth image never ran, because it was linked with the **QEMU** linker
script (`linker/qemu.ld`, `ORIGIN = 0`). Every absolute address in it was
16 MiB below the handover address, so the kernel's very first store — the
return address on the stack — went outside DRAM and the CPU stalled on the
bus with no exception and no output (`E-266`, `research/boot/BOARD-LINK-BASE.md`).

**This write is the fourth image's content, linked for the board.** Nothing
about the hardware changes; what changes is that the image can now be
*built*, and that a wrong one cannot be built by accident.

| | |
|---|---|
| container | `~/backups/2026-11-10-board5-linkbase-fix/our-boot.bin` |
| size | 360 448 B = **22 blocks** = **704 sectors** (the kernel grew by 11.7 KiB since the fourth image) |
| SHA-256 | `b632d4a8e02b2d8c7b9f6846067afab14ec7e42c528ee7b39c1975ca114837c3` |
| flat kernel | `~/backups/2026-11-10-board5-linkbase-fix/tb176fl-kernel.bin`, SHA-256 `514411c162494c83b22ce6e8b457d20fb02cc0dd691002e4f03023b9fdd87c29` |
| build | `scripts/build-board-image.sh` — the **only** way to make a board image |
| owner approval | **given** (2026-11-10, 12:44) |
| **status** | ✅ **written and verified** — 82 pages byte for byte, 0 partially written; the image **boots**: handover delivered, twelve milestones, `TB176FL_BOOT_OK` (`E-277`). Its probe failed on the I²C bus — the next defect (`E-278`). |

### What makes this image different from the fourth

Only the **link base**, and the checks that go with it:

| | fourth image | fifth image |
|---|---|---|
| linker script | `linker/qemu.ld` (`ORIGIN = 0`) | `linker/board.ld` (`ORIGIN = 0x60408000`) |
| `.vector_table` | `0x00000000` | `0x60408000` |
| `__stack_top` | `0x0105D480` (**outside DRAM**) | `0x614681C0` (inside System RAM) |
| heap (16 MiB) | `0x0004D470`–`0x0104D480` (**outside DRAM**) | `0x604581B0`–`0x614581C0` |
| SP literal in the image | `0x0105D480` | `0x614681C0` |

`scripts/ram-boot-image.py --board` **refuses** an image whose layout is not
the board's — the vector table's address, the stack, the heap, the image's
end, and the SP literal read out of the image against the linker's symbol.
The gate runs that check on every build (stage "board image (link base)").

### Before the write: a **cold** start

The fourth attempt's loader ran a **warm** DDR init (no
`RSLR=0x0 RDGR=0x5A..DDR3..` line) and its microsecond counter was not
reset — the board had come back from the `b` (RESETDEVICE) with the
always-on SRAM's state intact (`research/boot/BOARD-LINK-BASE.md` §6). The
owner should therefore bring the book back with the **power off**:

1. disconnect the micro-USB (the battery is connected, so the book stays on
   until the USB is gone — hold **POWER** to switch it off first);
2. hold **HOME** («вход в главное меню»);
3. reconnect the micro-USB, directly into the Mac, no hub;
4. keep holding HOME until the Mac enumerates `0x2207:0x290a`;
5. release HOME.

### The backup range

The image is 704 sectors, so the backup must cover **704** sectors from
`0x8000` — 32 more than the last one.

```sh
scripts/nand-partition-backup.py --offset-sector 0x8000 --size-sectors 704 \
    --out "$HOME/backups/2026-11-10-nand-boot-write-board5"
```

The **current** content of that range is the broken fourth image; the
backup of it is already on disk at
`~/backups/2026-11-10-nand-boot-write-probe/`, and this new backup is the
pre-write state of the next write.

### Build, write and verify

**The image to write is the archived file, not a fresh build.** The build
below is in the plan for the record — it reproduces the approved bytes
**only in this checkout's path**: the kernel is its own cargo workspace, its
path dependencies live outside it, and rustc therefore writes their
**absolute** source paths into the ELF — so the same commit hashes
differently elsewhere (`b632d4a8…` here, `32f3e7d4…` in `/tmp`). Both are
correct images; they are different bytes, and only the archived one is the
approved one (`E-271`). **Write the archived file; do not rebuild it
somewhere else.**

```sh
# build (the only path to a board image) — reproduces the approved bytes
# only at this path; the archived copy below is the one to write
OUT_DIR=/tmp/board5 scripts/build-board-image.sh

# preflight — reads only; it never writes
python3 scripts/board-write-preflight.py \
    --image ~/backups/2026-11-10-board5-linkbase-fix/our-boot.bin \
    --backup "$HOME/backups/2026-11-10-nand-boot-write-board5" \
    --expect-sha256 b632d4a8e02b2d8c7b9f6846067afab14ec7e42c528ee7b39c1975ca114837c3

# write (destructive, owner-approved)
rkflashtool w boot < ~/backups/2026-11-10-board5-linkbase-fix/our-boot.bin

# verify, page-wise (E-263)
rkflashtool r 0x8000 704 > /tmp/board5/boot-after.bin
python3 scripts/boot-readback-verify.py \
    --image ~/backups/2026-11-10-board5-linkbase-fix/our-boot.bin \
    --readback /tmp/board5/boot-after.bin
```

**The EBC fix does not touch this image.** The branch `feature/ebc-frame-ending`
changes the panel's frame path, and this image is a **probe**: under the
`vcom-probe` feature the frame path is unreachable, the linker drops it, and
the branch builds the *same* bytes as `main` (`b632d4a8…`, verified from
scratch). So merging that branch cannot change what the fifth write puts on
the board — the frame path arrives with the **sixth** image, the one that
actually drives the glass (`E-271`).

**The preflight is the fourth write's lesson, made mechanical.** It reads the
file that is about to be written and checks: the **sha256** is the expected
one, the **loader's own eight rules** accept it, the kernel payload's **stack
pointer is inside the System RAM** and its reset vector is a branch (the
exact defect that hung the board — `E-266`), the **rollback** on disk covers
the write's range, and it reports whether the **loader is enumerated**. Run
against the broken fourth image it fails with *"the kernel's stack pointer is
0x0105d480, outside the board's System RAM — the board would stall on its
first store, in silence"*.

It reads; it never writes. The write stays a human decision.

**⇒ and since 2026-11-12 the preflight asks the register too** (`E-343`).
Everything above is the image's **own account of itself**, and the same build
wrote that account — so all of it can hold for an image that was never
prepared and never approved. The preflight therefore also reads
`research/device/prepared-images.json` and refuses unless the file is **in the
register**, its entry says **`approved`**, and the owner's approval is bound to
**this hash** (`E-271` — the approval covers the archived file, not the
recipe). The refusal names which of the three is missing. The approval itself
is recorded by `scripts/prepared-images.py approve`, and a routine
`prepared-images.py add` cannot erase it. **⇒ the way back to the factory's
reader is a different road**: the restore writes the *factory's own* bytes and
has its own preflight (`docs/flashing/FACTORY-RESTORE.md`, `E-338`).

**There is no cheaper way to try the image.** The RAM boot (`M`/`B`) looks
like a flash-free rehearsal, but it was **already tried on 2026-11-09 and did
not boot**: the loader's `EXECUTESDRAM` arm parks the two addresses and
returns without jumping (`E-222`, `docs/flashing/RAM-BOOT-BRIEF.md` §9), and
the owner authorised it once, for that run. So the flash write is the only
route — which is why the image's **layout** is checked before it is written,
by the tools, rather than by the board.

### What the boot log must say

| line | expected | why |
|---|---|---|
| `RSLR=0x0 RDGR=0x5A..DDR3..bus width=16 col=10 bank=8 row=14 CS=1` | **present** | the loader's DDR init ran its full path — the cold start worked |
| `BUILD=====9` | **present** | the loader's counter was reset, i.e. a cold boot, not a warm one |
| `TB176FL-HANDOVER r0=0x00000000 r1=0x00000b71 r2=0x60000800` | **new** | our kernel reached its own console — the first line of the fourth attempt, and the one that was missing |
| `vcom-probe: rail up (ENABLE 0x20 → 0xAF)` | **new** | the rail came up (`E-261`) |
| `vcom-probe: chip held code=0 (0 mV) before this kernel wrote anything` | **new** | what the chip held **before** this kernel wrote anything — `0` on a unit nobody programmed (`E-304`) |
| `vcom-probe: keeping the chip's own code 150 (1500 mV) — it is inside the panel's range (−2.5 … −0.3 V), so it is the voltage this unit was told to use` | **new** | printed only when the held code is **inside** the panel's range: then the chip's own code is kept (`E-304`) |
| `vcom-probe: chip echoed vcom1=0x96 vcom2=0x40 → code=150` | **new** | the read-back proves the I²C path end to end |
| `vcom-probe: code=150 (1500 mV — the rail reads −1.500 V against GND, UNCONFIRMED) — rail up, measure now` | **new** | the line to measure against — the voltage is still unverified (`E-304`) |
| `vcom-probe: rail down` | **new** | the rail is taken down again |
| `panel: hw=mmio mode=0 chunks=0 bytes=0 frame=NO-DONE error=the frame was never driven waveform=container` | **new** | the **probe** ran, and nothing else: under `vcom-probe` the frame path is unreachable, so the panel was never driven and every counter is zero **on purpose** (`E-275`). `waveform=container` — and not `waveform=synthetic` — says the loader staged this board's own container into the EBC window (`0x6BE00000`, `E-210`), so the next image can drive the panel with the panel's **own** phase table |
| `panel: geometry=600x800 words=0 irq=0x00000000 img=BAD codes=0/0ph win=0x00000000` | **new** | the same zeroed frame counters, on the second line. `img=BAD` here is **expected**, not a defect: no frame was composed, so the EBC's image address was never programmed (`E-275`) |
| `vcom-probe: …` | **present** | the probe's own story — the rows above |
| `TB176FL_BOOT_OK` | unchanged | the twelve milestones still complete |

> **A grep of the image says nothing about what it will print.** The compiler
> lays these short console strings out as **individual immediate byte stores**
> (`mov r1, #84` = 'T', `mov r1, #66` = 'B', …), so `TB176FL-HANDOVER`,
> `panel: hw=mmio` and `r0=0x` are **absent from the image's bytes** — 0 hits,
> counted by byte — while the lines themselves are in the binary, and they were
> printed in every earlier boot (`E-237`, `E-242`, `E-244`, `E-258`). The
> disassembly is what shows them (`E-274`). Read the table above as *what the
> console must say*, not as *what to search for in the file*.

If `TB176FL-HANDOVER` is missing **from the log**, the image is still wrong —
and the gate's check is where to look first.

## The sixth image: the probe, with the I²C pads muxed (2026-11-10, 13:00)

The fifth image **boots** — the handover is delivered, the twelve milestones
complete, `TB176FL_BOOT_OK` is printed (`E-277`). But its **probe failed**:
the I²C transaction timed out (`Bus(Timeout)`) and no rail came up, so there
was no voltage to measure.

The reason is in the factory's own bytes: the factory muxes the **I²C1 pads**
before its I²C driver probes the bus (`rk29_i2c1_io_init`, kernel file
`0x40518` — `gpio1a7_i2c1scl` and `gpio1a6_i2c1sda`, function **1**), and this
kernel did no pad muxing at all (`E-278`).

So the sixth image is **another probe** — with the mux, and with a failure
report that says what the bus actually looked like.

| | |
|---|---|
| container | `~/backups/2026-11-10-board6-i2c-fix/our-boot.bin` |
| size | 360 448 B = **22 blocks** = **704 sectors** |
| SHA-256 | `fb6594a18ce5f2cbe8150e384fdffcf7f3b236f1f5cc081162fc2befaf775d44` |
| flat kernel | `…/tb176fl-kernel.bin`, SHA-256 `4c9846af81318739d380fa5d357b86f57216eb87249bf33e7d5a5ba5feb80905` |
| build | `OUT_DIR=… BOARD_VARIANT=probe scripts/build-board-image.sh` |
| owner approval | **pending** |

### What it adds to the fifth

| | fifth image | sixth image |
|---|---|---|
| the I²C1 pads | left as GPIOs — the bus timed out | muxed to **I²C1**, the factory's own value |
| the failure report | one word (`Bus(Timeout)`) | the pads' functions and the controller's five registers |
| the glass | **not** excited | **not** excited |
| the panel drive | not in the image | not in the image |

### The procedure

The same four steps as the fifth write — **back up, preflight, write, verify**
— with the range taken from the new image's size.

### What the boot log must say

| line | expected | why |
|---|---|---|
| `TB176FL-HANDOVER r0=0x00000000 r1=0x00000b71 r2=0x60000800` | **present** | our kernel reached its own console |
| `vcom-probe: rail up (ENABLE 0x20 → 0xAF)` | **new** | the rail came up — the I²C path works end to end, for the first time |
| `vcom-probe: chip id=0x1A` | **new** | the chip answered |
| `vcom-probe: chip held code=0 (0 mV) before this kernel wrote anything` | **new** | what the chip held **before** this kernel wrote anything — `0` on a unit nobody programmed (`E-304`) |
| `vcom-probe: keeping the chip's own code 150 (1500 mV) — it is inside the panel's range (−2.5 … −0.3 V), so it is the voltage this unit was told to use` | **new** | printed only when the held code is **inside** the panel's range: then the chip's own code is kept (`E-304`) |
| `vcom-probe: chip echoed vcom1=0x96 vcom2=0x40 → code=150` | **new** | the read-back proves the I²C path |
| `vcom-probe: code=150 (1500 mV — the rail reads −1.500 V against GND, UNCONFIRMED) — rail up, measure now` | **new** | **the line to measure against** — the window is open for about 30 s (`E-304`) |
| `vcom-probe: holding the rail up ~30 s (a calibrated spin: …)` | **new** | the window's countdown — the meter goes on **VCOM** and **GND** now |
| `vcom-probe: rail down` | **new** | the rail is taken down again |
| `panel: hw=mmio mode=0 chunks=0 bytes=0 frame=NO-DONE error=… waveform=container` | **present** | the probe still replaces the panel drive — the glass is not excited (`E-275`) |
| `TB176FL_BOOT_OK` | **present** | the twelve milestones still complete |

**And if it fails anyway**, the two new lines say **why**:

| line | reading |
|---|---|
| `vcom-probe: i2c pads: sda=1 scl=1 (before: sda=0 scl=0)` | the pads **were** muxed — so the fault is not the mux |
| `vcom-probe: i2c regs: enable=0x… status=0x… events=0x… cmd=0x… ctrl=0x…` | `status` bit 1 is the **NACK** bit: the bus reached the chip and the chip refused. A `status` of zero with no events means the controller's **clock is off** — the open `CLKSEL` question (`E-278`) |

## The seventh image: the probe, with the I²C wait fixed (2026-11-10, 14:30)

The sixth image **muxed the pads** — `vcom-probe: i2c pads: sda=1 scl=1 (before: sda=0 scl=0)` — and the controller answered (`enable=0x00000061`: the divider `0x21` plus the run bit). The transaction still timed out.

The reason is in the factory's own **wait codes**: the controller raises event **bit 0** when the master *sends* a byte and **bit 1** when it *receives* one — the address phase and every **written** byte end with bit 0, and only a **read** byte ends with bit 1 (`E-279`). This kernel waited for bit 1 after every written byte, so the very first byte of the rail's first transaction hung forever.

The seventh image is therefore **another probe**: with the wait fixed, the factory's arming and mask reproduced, the bus-idle wait before every message, the factory's own 100 ms bound, the error bit reported as an error, the reset held for the factory's ~16.8 ms — and with a failure report that speaks in **short lines**, so that the console adapter cannot swallow it (the sixth image's report lost 100 bytes of itself).

| | |
|---|---|
| container | `~/backups/2026-11-10-board7-i2c-event/our-boot.bin` |
| size | 360 448 B = **22 blocks** = **704 sectors** |
| SHA-256 | `6b6377c5e0974ae73fa05f1819b69d5dbba8675685cff5e53cba9bc5d9cf01fa` |
| build | `OUT_DIR=… BOARD_VARIANT=probe scripts/build-board-image.sh` |
| owner approval | **given** (2026-11-10) — the write itself still needs the owner's hands: a cold start with HOME held |

⚠ **Write the archived container, do not rebuild it.** The tree has moved on
since that image was built — the eighth image's lane array (`E-281`,
`E-282`) is in it now — so a rebuild would produce a **different** image
with a different SHA-256, and the check below would refuse the one that
was verified. The archived file is the one the approval covers.

### What it adds to the seventh

| | sixth image | seventh image |
|---|---|---|
| the I²C wait | bit 1 after a written byte — an event the controller never raises | **bit 0** — the factory's own code |
| the arming | not reproduced | `0x14 \|= 0x83` before every phase, masked off after |
| the bus-idle wait | before the first message only | before **every** message |
| the bound | 1000 polls ≈ 77 µs | ≈ 100 ms — the factory's own bound |
| the error bit | looked like a timeout | reported as an error |
| the reset | released at once | held ~16.8 ms — the factory's own wait |
| the failure report | one line of 95 bytes | one **short** line at a time, with a pause between |

### The procedure

The same four steps as the fifth write — **back up, preflight, write, verify**
— with the range taken from the new image's size.

**The preflight reads the stamp.** A `board-image.stamp.json` sits next to the
archived container and says what the image **is**: the variant, the voltage it
programs (**1500 mV**, the chip's code 150 — the project's own candidate,
`E-304`) **and that the voltage is not a measurement**, the source it was
built from, and the hashes of the files it describes. The preflight re-hashes
the container against the stamp and **stops the write** if the stamp does not
describe the file about to be written — a stale stamp is caught here, not
after the write:

```sh
python3 scripts/board-write-preflight.py \
    --image ~/backups/2026-11-10-board7-i2c-event/our-boot.bin \
    --backup ~/backups/2026-11-10-nand-boot-write-board6 \
    --expect-sha256 6b6377c5e0974ae73fa05f1819b69d5dbba8675685cff5e53cba9bc5d9cf01fa
```

```
  PASS  image sha256     6b6377c5e0974ae73fa05f1819b69d5dbba8675685cff5e53cba9bc5d9cf01fa
  PASS  loader's rules   magic, addresses, page size, SHA-1 — kernel_size=336632
  PASS  kernel layout    stack=0x6146a310 (inside System RAM), reset vector is a branch
  PASS  stamp            our-boot.bin matches the stamp (6b6377c5e0974ae7…)
  ----  variant          probe
  ----  vcom             1500 mV (code 150) — UNCONFIRMED (the project's own default, not a measured voltage)
  ----  source           3512ef6 (feature/seventh-image) — the project's record
  ----  write range      sectors 0x8000..0x82bf (704 sectors, 360448 bytes)
  PASS  rollback         …/sector8000-2c0-part.bin (360448 bytes)
```

⚠ **The archived seventh image's own stamp still says 4700 mV.** It was
written on 2026-11-10, before the candidate changed; the line above is what
the **next** stamp says (`E-304`). The archived stamp is not rewritten — and
the preflight still passes, because it compares the **file** with the stamp
beside it.

The voltage line is the point of the whole thing: **1500 mV is this project's
own default, not a measurement** — which is exactly why this image is a probe
and the eighth one is not (`E-290`). And the default is now **inside the
panel's own range** (−2.5 … −0.3 V): 4700 mV, the candidate this image was
built with, was **outside** it, and would have put −4.70 V on the glass
(`E-304`).

### What the boot log must say

| line | expected | why |
|---|---|---|
| `TB176FL-HANDOVER r0=0x00000000 r1=0x00000b71 r2=0x60000800` | **present** | our kernel reached its own console |
| `vcom-probe: rail up (ENABLE 0x20 → 0xAF)` | **new** | the rail came up — the I²C path works end to end, for the first time |
| `vcom-probe: chip id=0x1A` | **new** | the chip answered |
| `vcom-probe: chip held code=0 (0 mV) before this kernel wrote anything` | **new** | what the chip held **before** this kernel wrote anything — `0` on a unit nobody programmed (`E-304`) |
| `vcom-probe: keeping the chip's own code 150 (1500 mV) — it is inside the panel's range (−2.5 … −0.3 V), so it is the voltage this unit was told to use` | **new** | printed only when the held code is **inside** the panel's range: then the chip's own code is kept (`E-304`) |
| `vcom-probe: chip echoed vcom1=0x96 vcom2=0x40 → code=150` | **new** | the read-back proves the I²C path |
| `vcom-probe: code=150 (1500 mV — the rail reads −1.500 V against GND, UNCONFIRMED) — rail up, measure now` | **new** | **the line to measure against** — the window is open for about 30 s (`E-304`) |
| `vcom-probe: holding the rail up ~30 s (a calibrated spin: …)` | **new** | the window's countdown — the meter goes on **VCOM** and **GND** now |
| `vcom-probe: rail down` | **new** | the rail is taken down again |
| `panel: hw=mmio mode=0 chunks=0 bytes=0 frame=NO-DONE error=… waveform=container` | **present** | the probe still replaces the panel drive — the glass is not excited (`E-275`) |
| `TB176FL_BOOT_OK` | **present** | the twelve milestones still complete |

**And if it fails anyway**, the report says **why** — in short lines, so that a
lost burst costs one line and not the whole report:

| line | reading |
|---|---|
| `vcom: pads sda=1 scl=1` and `vcom: pads0 sda=0 scl=0` | the pads **were** muxed — so the fault is not the mux |
| `vcom: st=0x02 …` | `status` bit 1 is the **NACK** bit: the bus reached the chip and the chip refused |
| `vcom: st=0x00 …` with `vcom: ev=0x00 …` | the controller ran and **nothing** happened on the bus — the phase never began |
| `vcom: ev=0x80 …` | the controller's **error** bit — the bus itself failed |
| `vcom: cmd=0x05 …` / `vcom: cmd=0x04 …` | the phase that was running when the report was taken: the address phase / a data phase |

## The eighth image: the panel, driven for real (2026-11-10)

The seventh image is still a **probe**: it brings the VCOM rail up, programs the
voltage, reads the chip back and holds the rail for about 30 seconds — and
the glass is **not** touched. It exists to answer one question the source
cannot: **what voltage does the rail actually carry?**

The eighth image is the one that **drives the panel**. It carries the three
fixes the panel drive needs and that the probe cannot exercise:

* the EBC's frame **ending** (`E-269`) — five writes, one formula;
* the EBC's **acknowledge** (`E-270`) — five writes on the driver's own
  shadow;
* the **phase table** (`E-273`) — the board's real table instead of 640
  zeros.

It cannot be built until the voltage has been **measured**: a
panel-driving image may not carry an unconfirmed bias (`E-272`,
`research/eink/VCOM-MEASURED-VOLTAGE.md`). The build fails closed — in the
kernel and in the script.

### What it adds to the seventh

| | seventh image | eighth image |
|---|---|---|
| the features | `…,panel-hw,vcom-probe` | `…,panel-hw` — **no** probe |
| the glass | **not** excited | driven for real |
| the VCOM voltage | the project's unconfirmed default (**1500 mV**, `E-304`) | **the measured one**, a constant in the image |
| the phase table | not staged — the probe replaces the panel drive | the board's own table, decoded by the factory's rule |
| the frame path | not in the image at all | in the image — the factory's ending and acknowledge |

*The probe column's voltage is the project's **candidate**, and the candidate
changed on 2026-11-11 (`E-304`): it is **1500 mV** now — inside the panel's
own range (−2.5 … −0.3 V), where the older **4700 mV** was not. The archived
sixth and seventh images carry that older candidate, and their bytes do not
move.*

### The procedure

**1. Measure.** The seventh image holds the rail up for about 30 s. Put the
meter on the rail in that window: one probe on **VCOM**, the other on
**GND**. Write down what the meter reads — in millivolts — and the date.

⚠ **The rail reads negative.** The panel's common back-plane is
**−2.5 … −0.3 V**, so the meter's number is a **negative** one, and the number
that goes into the next image is its **magnitude** — the console says so on
its own line (*the rail reads −1.500 V against GND*, `E-304`).

The probe's own console line says which voltage it *programmed*; the meter
says what the rail *carries*. If they differ, the rail does not carry the
programmed voltage — that is a finding, not a nuisance.

**2. Build.** The voltage is a **build-time** input, and the image comes
from the branch **`feature/seventh-image`** — the merge of the VCOM build-time
input (`E-272`) and the factory's phase table (`E-273`):

```sh
TEXET_VCOM_MV=<millivolts> TEXET_VCOM_MEASURED=<date> \
    BOARD_VARIANT=panel OUT_DIR=~/somewhere scripts/build-board-image.sh
```

The build **refuses** to produce a panel-driving image without a measured
voltage — the kernel says *"a panel-driving image needs a measured VCOM
voltage"*, and the script refuses before it starts. And it refuses a voltage
the **glass** cannot take: a panel-driving image outside **300 … 2500 mV**
is a **compile-time** error — the panel's own range, −2.5 … −0.3 V
(`E-304`). A measured number therefore has to pass **two** rails: it must be
traceable to a measurement, and it must be inside the band the datasheet
gives.

The build also leaves a **stamp** next to the image
(`board-image.stamp.json`) — and this is the one stamp whose voltage **is**
measured:

```
  PASS  vcom             1500 mV (code 150), measured 2026-11-XX
```

The number on that line is the **meter's** — 1500 mV is the *shape* of the
line, not a measurement, and the value that goes there has to land inside
300 … 2500 mV as well (`E-304`).

So the eighth image's stamp is a `build` stamp (the build's own), while the
fifth, sixth and seventh carry `record` stamps — written afterwards from the
project's record, because they were built before stamps existed (`E-290`).
Put the new image into the project's index with:

```sh
python3 scripts/prepared-images.py add \
    --id board8-panel --archive ~/backups/<date>-board8-panel \
    --title "the eighth image — the panel drive with the measured VCOM" \
    --status prepared
```

The script checks the stamp against the files before it writes the entry, so
the hashes in the manifest are never typed by hand — and the gate checks the
manifest afterwards (`scripts/check-prepared-images.py`), including the rule
that a panel image may not carry an unmeasured voltage.

⚠ **The earlier images' bytes do not move; the eighth's are new.** The
fifth is the archived file (`b632d4a8…`), the sixth another archive
(`fb6594a1…`), the seventh a third (`6b6377c5…`), and the eighth carries the
panel path and the phase table —
a different image, and a different size. The sector count for its backup
comes from the new image, **not** from 704.

**3. Back up, preflight, write, verify.** The same four steps as the fifth
write (above), with the range taken from the new image's size.

### What the boot log must say

| line | expected | why |
|---|---|---|
| `panel: hw=mmio mode=3 chunks=54 bytes=3456 nz=3361 crc=0x0aac1d35 frame=done waveform=container` | **present** | the panel was driven for real, in **mode 3** (`EPD_FULL_GL16`), with the board's own **sixteen-level** table — 54 phases of 64 bytes. **`nz=3361 crc=0x0aac1d35` is the proof that the table is the factory's**: the vendor's CRC-32 over the exact 3456 bytes that went into the EBC's own memory. `nz=0 crc=0x00000000` would mean the zeros are still on the board (`E-276`) |
| `panel: geometry=600x800 words=120000 irq=0x… img=ok codes=6480000/54ph win=0x02580320` | **present** | the frame's own counters. `img=ok` and `frame=done` are the two that matter: the EBC's image address checked out and the frame **finished** (`E-269`, `E-270`). The numbers themselves were already seen on the board in the third write (`E-258`) — the geometry, the word count and the window word are the board's own. The **code buffer is 6.5 MB** — one byte per source word per phase (`E-142`) — and the kernel **refuses** a refresh that does not fit the 16 MiB heap rather than dying of an out-of-memory |
| `panel: moved=480000/480000` | **present** | **how much of the picture the panel actually moves** (`E-284`). A pixel the board's own table leaves alone keeps its tone — ghost included — so a refresh that moved few pixels *drew* few pixels, and the image came out **half-drawn** (`E-282`). The eighth image carries the opposite extreme of every target, so the count must be the **whole** picture: `480000/480000`. A smaller number is the defect talking — the lane array regressed, and the glass would be drawn in part |
| `vcom-probe: …` | **absent** | the probe is not in this image |
| `TB176FL-HANDOVER r0=… r1=… r2=0x60000800` | **present** | our kernel reached its own console |
| `TB176FL_BOOT_OK` | **present** | the twelve milestones still complete |

⚠ **The mode changed on 2026-11-10 (`E-280`).** The eighth image drives the
panel in **mode 3**, not mode 2: the board's own table for mode 2 drives only
**two** of the sixteen grey levels, and out of it a black pixel gets **no
drive code at all** — a refresh on it cannot darken anything. Mode 3 reads
the sixteen-level `0xD1` table, the same one the partial refresh reads.

⚠ **And the lane array has to change with it (`E-281`, `E-282`).** The
board's own tables are indexed by (target grey, the tone the pixel is in
**now**), and the imbalance of the two polarities says where the drive
cancels out: **on the diagonal** of the `0xD1` row — a pixel already at its
target is **not moved**. So the array the driver builds per pixel must carry
the **page's previous tones**, and for a **full** refresh it must carry the
**opposite extreme** of each target (lane 15 for a target of 0…7, lane 0 for
8…15) — the strongest drive the table has, and the only one that moves
*every* pixel. A full refresh that carried the page's own tones could never
move, and so could never clean, a pixel that did not change.

**This is done in the kernel (2026-11-10, evening).** The zero array the
image used to carry was not a neutral placeholder: it put every pixel in
lane 0, and lane 0 *is* the diagonal for a black target — so **every black
pixel of the image got no drive at all**, and the panel would have been told
to lighten the whites and nothing else. The image would have come out
**half-drawn**, and a blank panel would have looked like "the glass does not
move". The kernel now builds the array (`firmware/drivers/src/lanes.rs`,
`full_refresh_lanes()`), and a *differential* refresh is **refused** rather
than driven with a guess — it needs the page's previous tone, and this path
has no page history yet. The simulator already behaves the way the fixed
kernel does (`crates/eink-simulator/src/lib.rs`, `E-282`).

The same trap as in the fifth write applies here: these lines are **immediate
byte stores** in the binary, not literals (`E-274`) — read them in the
**log**, not with a `grep` over the image.

**And the log can be read back for you.** The capture is the console's own
bytes *plus* the watcher's notes, and a note that lands inside a kernel line
is what shredded the first captures — the boot sentinel arrives as
`TB176FL_BOO` and `T_OK`, on two lines. The companion's **CONSOLE** view
strips the notes, puts the lines back together, cuts the capture into the
boots it holds and says **where the boot stopped** (the first of the twelve
milestones the log does not show) and **what the panel did**. Paste the
capture, or open one of the captures on the machine.

**What the log shows now:** the phase table's **size** (`bytes=3456`) *and its
content* (`nz=3361 crc=0x0aac1d35`) — the vendor's CRC-32 over the 3456 bytes
that went into the EBC's own memory. Before this, the console could not tell
640 zero bytes from 640 real ones, so that write would have said
**nothing** about the phase table — the very thing it carries. The number is
pinned by the code (`crates/platform-rk29/src/waveform_vectors.rs`, `E-273`)
and by the test `the_fingerprint_tells_the_real_table_from_the_zeros`
(`E-276`).

**What the eighth write is for:** the glass. Everything so far says the
driver *should* move it — the ending, the acknowledge and the phase table
are the factory's own bytes (`VERIFIED` instruction by instruction) — but
whether they do is still `BLOCKED_HARDWARE`. If the glass does not move
after this write, the next place to look is what the factory does between
the table and the frame, not the table itself.

## See also

* [`FLASHING-ROUTES.md`](FLASHING-ROUTES.md) — the four ways to flash this
  device, which one the vendor documents, and how the book is brought into
  MASKROM/LOADER mode so that `rkflashtool` (libusb, native macOS) can see it.
  Diagnostic verbs and the destructive set live in its canonical table.
* `tools/make-sdcard-update.sh` — builds the FAT32 SD-card update image.
* `scripts/device-watch.sh` — watches for the device and runs the read-only
  probes (`rkflashtool v` / `n` / `p`) the moment it appears.
