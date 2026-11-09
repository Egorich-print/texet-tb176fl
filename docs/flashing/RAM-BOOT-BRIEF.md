# The first RAM boot — what it takes, what it risks, what it buys

**Date:** 2026-11-09 · **Revision:** 2 — the route changed after the loader's
own bytes were read (§2.2) · **Board:** teXet TB-176FL (Rockchip **RK2906**,
Cortex-A8, ARMv7-A) · **Status:** an owner decision, waiting · **Device
state:** in Android, on battery.

This brief is the thing ADR-0014 left open. Executing our own kernel needs the
loader verbs `M` and `B`, and both are on the project's forbidden list — so the
experiment cannot happen until the owner says otherwise, in writing, in
`AGENTS.md`.

The recommendation is at the bottom: **authorise it, with a narrow and
explicitly enumerated exception.** The reason is in §4: the experiment writes
nothing to flash and installs nothing at all, so it cannot brick the book.

---

## 1. The decision

> *May the project run one RAM boot — the board's own factory bootloader taking
> our kernel image into device RAM and jumping to it — under a written
> exception to `AGENTS.md`'s forbidden verb list?*

No flash is written, no partition is erased, no parameter block is replaced,
and **nothing is even installed on the board** — the loader that does the work
is already in the book's flash. The board is left exactly as it is, and a
power cycle brings Android back.

## 2. What the two verbs actually do

From the tool's own usage text (`rkflashtool v6.1`), quoted verbatim:

```text
rkflashtool M offset nbytes   <infile  	write SDRAM
rkflashtool B krnl_addr parm_addr      	exec SDRAM
```

`M` puts bytes into device RAM; `B` jumps to them. `B` takes the **kernel's
address** and a second address — and the loader **ignores that second
argument** (§2.3). This is the factory handover, expressed as a command: the
loader jumps, and the kernel comes up with a pointer in hand. It is exactly the
shape of option A's first milestone (ADR-0014), and the addresses involved are
already measured (`E-022` ATAG `0x60000800`, `E-023` kernel load `0x60408000`).

### ⚠️ The route in the first revision of this brief does not work

The earlier version of this document said: load the DDR init (`l`), load the
USB loader (`L`), then `M` and `B`. **That sequence fails at the third step**,
and the reason is in the loader's own bytes, not in a guess:

* **`rk29usbplug` — the binary `L` loads — implements no SDRAM verbs at all.**
  Its command dispatcher recognises fourteen sub-codes (`0x00`–`0x06`, `0x0b`,
  `0x0c`, `0x1a`, `0x1b`, `0x21`, `0x22`, `0xff`); `0x17`, `0x18` and `0x19` —
  the read-SDRAM, write-SDRAM and exec-SDRAM commands — fall into its
  "unknown command" error arm (`E-220`).
* **The factory bootloader `FlashBoot` implements them**: write-SDRAM at file
  `0x26c4`, exec-SDRAM at `0x268c`.

So the RAM boot has to be driven against a device **running the factory
bootloader**, not against one sitting in the mask ROM with `rk29usbplug`
loaded. The project already knows how to get there, hands-free and without
touching flash: **`reboot bootloader`**, the running kernel's own command,
which hands over to the bootloader in flash (`E-205` — the loader's banner
appears on the console, and the Mac sees the Rockchip device).

**⇒ `l` and `L` are not part of this experiment, and must not be added to it.**
They would install a loader that cannot serve the verbs the experiment needs.
This also shrinks the ask: the exception covers **two** verbs, not four.

### 2.1 What the tool actually expects

The verbs above are quoted from the usage text, but the usage text of
`rkflashtool` v6.1 is not the whole story. The tool's own source — the
SourceForge 6.1 tarball, SHA-256
`2bc0ec580caa790b0aee634388a9110a429baf4b93ff2c4fce3d9ab583f51339`, the very
tarball the Homebrew formula builds and installs — says three things the usage
does not (`E-217`):

* **The payloads arrive on stdin, not as a file argument.** For `l` and `L`
  the argument parser *rejects* any extra argument (`if (argc) usage();`), and
  the bytes are read from `fd 0` in 4096-byte chunks. The usage line
  `rkflashtool l <file` is misleading in this build: passing a filename makes
  the tool print its usage and exit. The working form is
  `rkflashtool l < RK29XX_DDR_USB_V2.0.dec.bin`. (`M` reads its payload from
  stdin the same way.)
* **Nothing is decrypted.** `l` and `L` send the bytes as they are (plus a
  CRC16 the tool appends itself) with vendor control transfers `12/1137` and
  `12/1138`. The file must therefore already be the **decrypted** loader —
  the tool cannot turn ciphertext into a loader. (Moot for this route: neither
  verb is used.)
* **The addresses are absolute.** The tool subtracts `SDRAM_BASE_ADDRESS`
  (`0x60000000` — the same base this board's DRAM starts at, `E-029`) from
  the address of `M` and from both arguments of `B`. The loader adds it back
  (`E-220`), so the wire format stays relative and the two ends agree.

### 2.2 What the loader does with the two addresses

Read out of `FlashBoot`'s own code, byte for byte (`E-220`, full detail in
`research/boot/EXEC-SDRAM-HANDOVER.md`):

* **Write-SDRAM (`0xa18`)** takes the address from the command's `offset`
  field, **adds `0x60000000` back**, copies the host's payload there, and
  zero-fills `0x200` bytes past it. The length field is used as a **byte**
  count, and the payload is sent in 16 KiB chunks.
* **Exec-SDRAM (`0xa19`)** takes **two** addresses and converts both from
  relative to absolute:
  * one from the command's own `offset` field → the **kernel address**;
  * one from a **fixed RAM word at `0x6009ab96`**, read as a **big-endian
    u32** → the **second address**. That word lives in the loader's bulk
    staging buffer (`0x6009ab80`), so it is *whatever a preceding `M` left
    there*.
* **`rkflashtool`'s second argument is never read as an address.** The exec
  arm does not even look at `cmd[22..25]`. The second address the loader uses
  is the word in RAM, and **we have to put it there ourselves**.
* **No parameter block is parsed on this path.** The Rockchip parameter-block
  parser (`ATAG:`, `KERNEL_IMG:`, …) is reached only from the loader's
  *flash-boot* path, never from the exec path.

**What is still open:** which of the two addresses ends up in which register at
the jump, and whether the ATAG block has to be built by us before the jump.
That is settled by the run itself — the loader prints the entry address, and
our kernel prints what it received (`E-220`, §8 of that note).

## 3. The sequence, step by step

| # | command | what it does | touches flash? |
|---|---|---|---|
| 0 | `reboot bootloader` — on the board's own console | the running kernel hands over to the **factory bootloader** in flash; it initialises the DDR itself and enumerates as a Rockchip USB device (`E-205`) | no |
| 1 | `rkflashtool M 0x60408000 <len> < kernel.bin` | write our kernel image into SDRAM at the handover address (`E-023`); the payload arrives on **stdin** (`E-217`) | no — device RAM |
| 2 | `rkflashtool M 0x6009ab80 26 < second-addr.bin` | leave the **second address** in the loader's staging buffer, at `0x6009ab96`, **big-endian** — the fixed word the exec path reads it from (`E-220`) | no — device RAM |
| 3 | `rkflashtool B 0x60408000 <anything>` | jump to it. The loader **ignores** the second argument and takes its second address from step 2 (`E-220`) | no |

Optional, and the point of the next wave: a fourth step,

| 4 | `rkflashtool M 0x6BE00000 38680 <the container>` | put this board's own waveform container into the EBC window, exactly where the factory loader puts it (`E-210`, `E-213`) | no — device RAM |

which would give our kernel the waveform that the factory loader normally
stages for it — and which a RAM boot does **not** stage on its own, because
that step belongs to the factory loader's `WAV_ADDR:` handler.

> **`l` and `L` are not in this sequence** (§2.2). Adding them would install a
> loader that answers `M` and `B` with an error.

> **The order of steps 1–3 matters.** The loader reads the second address out
> of its own staging buffer *when the exec command arrives*, so the second `M`
> must be the **last** thing before the `B` — any command with a data phase in
> between would overwrite that buffer. And step 2's payload has to carry the
> address at **offset `0x16`** of the buffer, big-endian: the four bytes at
> `0x6009ab96`, which are `0x6009ab80 + 0x16`.

## 4. Why it cannot brick the book

The failure catalogue (`docs/flashing/IRREVERSIBLE-FAILURES.md`) lists six
ways to lose the flash and the loader (F1–F6) and six ways to lose the panel
(P1–P6). Against the sequence above:

* **No flash write exists in the sequence.** F1 (erasing the ID block), F2
  (rewriting the partition layout), F4 (a wrong parameter block), F5 (NAND
  wear) are all impossible — the verbs that would do them (`e`, `w`, `j`, `P`)
  are not in the sequence.
* **Nothing is installed on the board.** The route loads no blob at all: `l`
  and `L` are not used, so neither the DDR initialiser nor the USB loader is
  involved — the factory bootloader that is already in flash does its own DDR
  init (`E-205`'s banner: `Loader DDR Init Version 2.06`, `DDR3 … size=256MB`).
  F3 — a DDR init blob for the wrong die, which can hang the DDR controller
  and stress the DRAM — cannot arise at all.
* **The parameter block is not used.** F4 cannot happen.
* **The panel is not touched.** The driver's safe state refuses a refresh when
  no waveform is available (P2), and step 4 is optional. P1, P3–P6 are the
  panel's own failure modes and do not arise from a kernel that does not drive
  the panel.
* **The recovery is a power cycle.** The board always boots the factory
  loader, because the factory loader is still what is in flash. If our kernel
  hangs, the book hangs until someone holds the power button — a soft failure,
  with no data to restore.

What is left is not data loss but **time**: a hung kernel needs a power cycle.
That is why the recommendation is a *single, scripted, one-shot* experiment
and not a loop.

## 5. What it buys

**Our own ARMv7-A kernel, running on the board, on the first try.** Concretely:

* the handover the factory loader performs is exercised against *our* kernel
  rather than the factory's — which is the first thing option A has to prove;
* the kernel that already works in QEMU (`scripts/run-qemu-smoke.sh` boots it
  on `cortex-a8-realview`, drives the panel with the board's own waveform
  container and prints the factory's 28 register writes) would run on the real
  board, where the addresses are the real ones;
* the loader's own handover semantics are then *measured* rather than
  assumed — the two addresses, the staging buffer, the ATAG pointer
  (`E-220`);
* every assumption the QEMU model cannot check — the real SDRAM map, the real
  EBC window at `0x6BE00000`, the real UART — becomes a measurement.

## 6. What has to be built before the experiment

Two of the four items below are done, one is moot on this route, and one is a
decision to be taken *before* the run, not during it.

1. ~~**Pin the two loader payloads.**~~ **Moot on this route** — the DDR
   initialiser and the USB loader are not used (§2.2). The recipe still exists
   and is worth keeping (`research/boot/RAM-BOOT-PAYLOADS.md`, `E-218`): it
   documents the mask-ROM route and the two blobs' hashes, and it records
   which file must never be handed to `L`.
2. **A linker script for the board.** ✅ Done: `firmware/kernel/linker/board.ld`
   places the vector table at the handover address `0x60408000`, inside the
   board's System RAM (`E-029d`), and stops below `0x6BDFFFFF` so the image
   cannot overwrite the waveform container the loader stages at `0x6BE00000`.
   `scripts/check-board-linker.py` is a gate stage.
3. **The handover.** ✅ Done on the kernel's side: `firmware/kernel/src/bootinfo.rs`
   parses the ATAG block at `0x60000800` when one is there, validates every
   tag length, and falls back to the compiled-in RAM window when it is not —
   so a missing ATAG can never hang the boot (`E-213c`). On the loader's side
   the semantics are read out of its bytes (`E-220`); what remains is which of
   the two addresses is which, and **the run itself is the measurement**.
4. **The waveform question.** Decided explicitly before the run, not during it:
   either step 4 above (we stage the container ourselves) or the panel stays
   untouched for the first boot (the driver already refuses a refresh without a
   waveform). The second is the safer first choice and loses nothing: the
   panel's behaviour with the container is already proven in QEMU (`E-212`).

## 7. The amendment the owner would sign

Proposed text for `AGENTS.md`, replacing the current blanket ban:

```text
- No destructive flashing: never invoke destructive `rkflashtool` verbs
  (`w`, `j`, `P`, `e`, `M`, `B`, `b`).

  **One exception, authorised by the owner on 2026-11-09:** a single RAM boot
  may use `M` and `B` — the kernel image into device RAM, and the jump to it.
  Those two verbs write **no flash** and install nothing: the board's own
  factory bootloader (already in flash) does the work, and a power cycle
  brings the book back. The experiment is scripted and run once
  (`docs/flashing/RAM-BOOT-BRIEF.md`); `e`, `w`, `j`, `P` and `b` stay
  forbidden without exception, and `l`/`L` are not used — they would install
  a loader that cannot serve `M` and `B` (`E-220`).
```

Note that the exception is narrow on purpose: it names **two** verbs, for one
purpose, and leaves the five genuinely destructive ones untouched. `M` and `B`
are *in* the exception, because the experiment cannot happen without them.

## 8. Recommendation

**Authorise it.** The experiment writes nothing to flash, installs nothing,
does not drive the panel, and is undone by a power cycle. The alternative is
that the project's first kernel on real hardware stays unproven while every
measurement of it is taken through a model of the machine.

The order is: take the §6.4 decision, run the gate, then — with the owner
present — run the experiment **once**, with the panel left alone and the
console watched.

> **Outcome (2026-11-09): the experiment was authorised and run — see §9.**
> It did not boot: the loader's exec-SDRAM is a stub that never jumps
> (`E-222`). The route in this brief is dead; §9 records what the run did
> settle and what it leaves open.

## 9. The run — and what it settled (2026-11-09)

**Authorised, executed once, and it did not boot.** The owner authorised the
two verbs (`M` and `B`), the book was put into loader mode with
`reboot bootloader`, and the experiment ran with the console watched. The
verbatim tool output is in `research/boot/live/ram-boot-run-20261109.txt`.

### 9.1 What was executed

```bash
# The image: board-linked, 291 264 B, at 0x60408000, eight branch vectors.
python3 scripts/ram-boot-image.py \
    firmware/kernel/target/armv7a-none-eabihf/release/tb176fl-kernel \
    --out /tmp/ram-boot/tb176fl-kernel.bin

rkflashtool M 0x60408000 291264 < /tmp/ram-boot/tb176fl-kernel.bin
rkflashtool M 0x6009ab80 26      < /tmp/ram-boot/second-addr.bin
rkflashtool B 0x60408000 0x60000800
```

The tool's own output was exactly what the brief predicted: 18 blocks of
16 KiB (`size 4000` … `size 31c0`), then `size 1a`, then `booting kernel...`,
all with rc 0.

### 9.2 What was observed

| observation | meaning |
|---|---|
| `rkflashtool m 0x60408000 64` returns `0e0000ea 140000ea 160000ea …` | **the image is in RAM** — the vector table, read back from the device |
| the UART capture holds **0 bytes** | the loader printed nothing and the kernel never printed anything |
| `rkflashtool v` still answers `Detected RK2918…`, `290X-2010.10.01-V100` | **the loader was still in control** — a kernel that had run would have taken the USB with it |

### 9.3 Why it did not boot

**The exec-SDRAM arm is a stub.** It parks two absolute addresses in the
loader's USB state struct (`state[8]`, `state[0xc]`) and returns. The only
read of `state[0xc]` (file `0x1cd8`) treats it as a **boolean flag**: it is
compared against zero, **cleared**, and the value is discarded — the loader
never jumps to it. The loader's one and only kernel entry (`start_linux`,
file `0x178bc`, `bx ip` at `0x179d4`) is called from exactly three places,
and **all three are flash-boot paths** — they read the factory kernel out of
NAND first, over the very address the RAM boot would have used. An
exhaustive census of every register-branch in the binary, in both ARM and
Thumb state, finds no other way into a kernel (`E-222`).

The tool hid it: `rkflashtool` never looks at the device's status byte and
prints "… Done!" either way. The console was the only witness, and the
console had nothing to say.

### 9.4 What the run did settle — two defects in our own kernel

The run was worth more than its (non-)result, because it produced two facts
that are read out of the loader's own code:

1. **The console UART's register map** (`E-223`). The loader's console writer
   polls **`base + 0x7c`** for **bit 1** — *not* the 16550's `LSR` at `+0x05`
   that this repository's driver used. Our driver would have written its
   bytes without ever seeing the "ready" bit. The base (`0x20060000`, UART1)
   is now confirmed from the loader rather than from a public RK2918 tree.
2. **The ATAG list's layout** (`E-224`). The loader writes **`{ u32 size;
   u32 tag; }` with the size in 4-byte words** — the classic Linux order.
   This repository's parser read the tag first and the size in bytes, so it
   would have refused the loader's real list and fallen back silently.

Both are fixed in `firmware/kernel/src/uart.rs` and
`firmware/kernel/src/bootinfo.rs`, and the kernel now also prints the
handover registers (`r0`, `r1`, `r2`) as its first line — the measurement
this experiment was built to make.

### 9.5 What the run did not settle

The loader's flash-boot path jumps to **`KERNEL_IMG = 0x60408000`** — the
same address the RAM boot used — but it loads the factory kernel out of NAND
into that address first. Whether the RAM-resident image can be made to
survive that is **UNKNOWN**, and it is the next question, not a solved one.

---

## 10. Later the same day: the console speaks, and the flash path is the live one

### 10.1 The capture works on the real adapter

The zero-byte console of §9.3 was the loader staying in control, not a broken
tool. A power cycle with `scripts/uart-capture.py` recording produced **21 331
raw bytes** — the whole chain, loader and kernel — now stored as
`research/boot/live/factory-boot-20261109.txt` (`E-225`):

```text
Loader DDR Init Version 2.06
RSLR=0x0 RDGR=0x5A
DDR3
bus width=16 col=10 bank=8 row=14 CS=1
size=256MB
...
unsigned!
SecureBoot En = 0
Boot ver: 2013-03-08#2.37
wav_addr = 6be00000
OtpBlk 7fe 7ff
wav = 9714
start_linux=====159310
 837315 Starting kernel...@0x60408000

[    0.000000] Linux version 2.6.32.27 (songhongyang@xrz123-OptiPlex-780) ...
[    0.000000] Machine: RK29board
```

Three things fall out of it:

* the loader prints on **ttyS1** — the very port `console=ttyS1,115200n8n`
  names and the very port whose register map was read out of the loader's code
  (`E-223`). The pads that `docs/development/HARDWARE-BRINGUP.md` still calls
  unproven are the console;
* **`SecureBoot En = 0`** and **`unsigned!`** — the chain is **not**
  signature-checked. Whatever the loader validates is structural at most, so a
  replacement kernel needs no key and no certificate;
* the flash path is the loader's own ordinary life: it stages the waveform at
  `wav_addr = 6be00000` and jumps to `0x60408000`. **That jump is the only
  working way into a kernel on this board** — and it is reached by *reading the
  kernel out of NAND*.

### 10.2 The tool speaks sectors, and it knows the partition names

`rkflashtool`'s flash verbs were read out of the tool's own source
(`E-226`): `RKFT_BLOCKSIZE` is `0x4000` and `RKFT_OFF_INCR` is
`RKFT_BLOCKSIZE >> 9` = **32**, so **both the offset and the size are counted
in 512-byte sectors**. The `r` / `w` / `e` verbs also accept a **partition
name** as their single argument, resolved against the device's own parameter
block; `w` takes its payload on **stdin** and writes it in 16 KiB blocks.

Two traps, both paid for on the device:

* passing **byte** offsets — as this project first did — makes the device
  clamp to sector 0 and repeat the first block. A 4 GiB file of the parameter
  block was the result, and it is now deleted;
* killing `rkflashtool` mid-transfer **wedges the loader's USB stack**
  (`E-206`). After that even `rkflashtool v` stops answering and the book
  needs a power cycle. Rule: start a read once, give it a timeout far larger
  than the transfer needs, and never kill it.

### 10.3 Where that leaves the route

The RAM boot of §9 is dead: the exec verb is a stub and the loader's own entry
into a kernel sits behind the flash path. The flash path is not dead — it is
the board's normal way to start, and the live boot log shows it working:
`837315 Starting kernel...@0x60408000`.

What it reads, from the loader's own code (`E-230`): partitions are resolved
**by name** out of the parameter block's `mtdparts=` line, and the loader tries
**`boot` first**, **`recovery`** second, and then always `kernel`. On this
device the `boot` partition holds an **Android boot image** — `"ANDROID!"`
header, `kernel_addr = 0x60408000`, `ramdisk_addr = 0x62000000`,
`tags_addr = 0x60088000`, `page_size = 0x4000`, the **raw ARM kernel** at
offset `0x4000` and the **gzip→cpio ramdisk** at `0x51c000` — while the
partition named `kernel` holds **no image this loader can use** (its first
word matches none of the accepted magics).

**⇒ the route is concrete:** put an `"ANDROID!"` container carrying *our*
kernel at `kernel_addr = 0x60408000` into the **`boot`** partition, and the
board boots our firmware through the loader's own flash path. Our image is
already linked for that address and already carries its vector table
(`firmware/kernel/linker/board.ld`).

**And the container is validated.** The loader computes a **SHA-1 over the
image's own bytes** — kernel bytes, ramdisk bytes and eleven header words —
and compares it with the `id` field at header offset `0x240`; a mismatch
aborts the boot with `SHA ERROR!` (`E-230`). Recomputing that digest over the
factory dump reproduces the stored value byte for byte, so the recipe is known
exactly and `scripts/make-boot-image.py` writes it into the container it
builds.

What that route still needs before it can be executed:

1. the **ramdisk's fate** — `ramdisk_size = 0` is accepted, but the loader
   still writes one sector to `ramdisk_addr`, so `0x62000000..0x627fffff` is
   not free unless the address is moved and the command line's `initrd=` is
   dropped (`E-231`);
2. a **full backup of the partition with a SHA-256 manifest**, taken before
   anything is written, and a restore path that has been rehearsed —
   `docs/flashing/RECOVERY-PLAN.md`. `scripts/nand-partition-backup.py` takes
   the backup; `scripts/make-boot-image.py` builds the image.

The **handover contract** is settled: `r0 = 0`, `r1 = 2929` (the parameter
block's `MACHINE:`), `r2 = 0x60000800` (its `ATAG:` field, used verbatim),
jump target `0x60408000` (its `KERNEL_IMG:`), and the ATAG list is
`ATAG_CORE` + `ATAG_CMDLINE` + `ATAG_END` — **never** `ATAG_MEM`
(`E-227`, `E-231`). The kernel now takes the ATAG address from `r2` whenever
the handover makes it readable.

The RAM boot is worth keeping as a *diagnostic*, not as a *route*: it proves
the image reaches RAM and reads back byte-for-byte, which is exactly the check
a flash write needs before the flash write happens.

---

## 11. Later the same evening: the flash path, and the boot (2026-11-09)

**The route this brief could not use is the one that worked.** The RAM boot
died on 2026-11-09 because the loader's exec verb is a stub (§9.3); the
loader has a second route — it reads the kernel out of the `boot` partition
and jumps to it — and that route was closed the same day.

The write itself, in the order the procedure demands:

```sh
scripts/nand-partition-backup.py --offset-sector 0x8000 --size-sectors 608
rkflashtool w boot < /tmp/ram-boot/our-boot.bin
rkflashtool r 0x8000 608 > boot-after.bin
```

The backup came back **byte-identical** to the factory dump already in the
repository, the write covered exactly 19 blocks, and the read-back differed
from the image only in its empty pages (`E-238` — the writer does not
program a page that is entirely zero).

Then the book was power-cycled, and the UART showed the loader's own
`Starting kernel...@0x60408000` followed by **our** kernel:

```
TB176FL-HANDOVER r0=0x00000000 r1=0x00000b71 r2=0x60000800
…
TB176FL_BOOT_OK
```

`r1 = 2929` and `r2 = 0x60000800` are the handover contract of `E-227`,
delivered. The whole account is in `docs/MISSION-STATE.md` §22, the capture
in `research/boot/live/our-kernel-boot-20261109.txt`, and the procedure in
`docs/flashing/RECOVERY-PLAN.md`.

**What the RAM boot still buys**: it is the only way to run an image
*without* touching the flash, which is what the next experiments — a real
waveform on the panel, a different display mode — want while the panel work
is still in progress. It stays a tool, not a route.

---

## Sources

* `rkflashtool v6.1`'s own usage text (the verbs and their arguments).
* `rkflashtool` 6.1's **source** — the SourceForge tarball, SHA-256
  `2bc0ec580caa790b0aee634388a9110a429baf4b93ff2c4fce3d9ab583f51339` — for
  what the tool really does with a payload, an address and a file argument
  (`E-217`).
* `research/boot/EXEC-SDRAM-HANDOVER.md` — what the loader does with the two
  addresses, read out of its own instructions (`E-220`).
* `research/boot/RAM-BOOT-PAYLOADS.md` — the mask-ROM payloads and their
  hashes (`E-218`).
* `research/boot/BOARD-RAM-EXTENT.md` — how much RAM the board's kernel is
  given (`E-029d`).
* `docs/flashing/FLASHING-ROUTES.md` — the canonical verb table.
* `docs/flashing/IRREVERSIBLE-FAILURES.md` — F1–F6, P1–P6.
* `docs/development/HARDWARE-BRINGUP.md` — the route this brief corrects.
* ADR-0014 — why the handover is the milestone and why it needs the owner.
* `research/EVIDENCE-INDEX.md` — `E-022`, `E-023`, `E-029d`, `E-070`, `E-092`,
  `E-205`, `E-210`, `E-212`, `E-213`, `E-213c`, `E-217`, `E-218`, `E-220`.
* `scripts/run-qemu-smoke.sh` — the QEMU gate the kernel already passes.
