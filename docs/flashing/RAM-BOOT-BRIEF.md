# The first RAM boot — what it takes, what it risks, what it buys

**Date:** 2026-11-09 · **Board:** teXet TB-176FL (Rockchip **RK2906**, Cortex-A8,
ARMv7-A) · **Status:** an owner decision, waiting · **Device state:** in Android,
on battery.

This brief is the thing ADR-0014 left open. Executing our own kernel needs the
loader verb `B`, and `B` is on the project's forbidden list — so the experiment
cannot happen until the owner says otherwise, in writing, in `AGENTS.md`.

The recommendation is at the bottom: **authorise it, with a narrow and
explicitly enumerated exception.** The reason is in §4: the experiment writes
nothing to flash, so it cannot brick the book.

---

## 1. The decision

> *May the project run one RAM boot — the loader loading a DDR init and a USB
> loader into device RAM, our kernel image written into device RAM, and the
> loader jumping to it — under a written exception to `AGENTS.md`'s forbidden
> verb list?*

No flash is written, no partition is erased, no parameter block is replaced.
The board is left exactly as it is, and a power cycle brings the factory
loader back.

## 2. What the four verbs actually do

From the tool's own usage text (`rkflashtool v6.1`), quoted verbatim:

```text
rkflashtool l <file             	load DDR init (MASK ROM MODE)
rkflashtool L <file             	load USB loader (MASK ROM MODE)
rkflashtool M offset nbytes   <infile  	write SDRAM
rkflashtool B krnl_addr parm_addr      	exec SDRAM
```

`B` takes **two addresses** — the one the kernel is at, and a second one whose
meaning the tool does not define. That is the factory handover, expressed as a
command: the loader jumps, and the kernel comes up with a pointer in hand. It
is exactly the shape of option A's first milestone (ADR-0014), and the
addresses involved are already measured (`E-022` ATAG `0x60000800`, `E-023`
kernel load `0x60408000`). **What the second address has to point at is the
one open question of this brief — §6.3.**

### ⚠️ The earlier route was wrong three times

`docs/development/HARDWARE-BRINGUP.md` used to describe the RAM-boot path as
*"`l`/`L` followed by `m` (read SDRAM) and `B` (exec)"*. That is wrong in three
places, and all three matter:

* **`m` reads, `M` writes.** The kernel has to be *put* into SDRAM before it
  can be jumped to — that is `M`. The old route described reading, which
  accomplishes nothing.
* **`B` is forbidden**, which is the whole reason this brief exists. The old
  route named it as the preferred first experiment while the canonical table
  (`docs/flashing/FLASHING-ROUTES.md`) forbade it.
* **The file it named for `L` is the wrong one.** The old route's step 2
  pointed at `research/factory-firmware/extracted/carved/rockchip_usbplug_loader.bin`
  — which is the raw **encrypted** BOOT section, not a loader (§3.1).

So authorising `B` alone would not be enough: **`M` has to be authorised too.**

`M` writes to device RAM, not to flash. It is the same class of operation as
`l` and `L`, which the canonical table already calls "write-ish to device
RAM" and gates behind human approval.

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
  `rkflashtool l < RK29XX_DDR_USB_V2.0.dec.bin`.
* **Nothing is decrypted.** `l` and `L` send the bytes as they are (plus a
  CRC16 the tool appends itself) with vendor control transfers `12/1137` and
  `12/1138`. The file must therefore already be the **decrypted** loader —
  the tool cannot turn ciphertext into a loader.
* **The addresses are absolute.** The tool subtracts `SDRAM_BASE_ADDRESS`
  (`0x60000000` — the same base this board's DRAM starts at, `E-029`) from
  the address of `M` and from **both** arguments of `B`. `B`'s second argument
  is an **address**, not a length.

## 3. The sequence, step by step

| # | command | what it does | touches flash? |
|---|---|---|---|
| 1 | `rkflashtool l < RK29XX_DDR_USB_V2.0.dec.bin` | load the **DDR initialiser** (Rockchip's "TPL") — `RK29XX_DDR_USB_V2.0.dec.bin`, 3 840 B, SHA-256 `da2a4aa3…`, the blob that prints `Loader DDR Init Version 2.06` (`E-074`, `E-218`). Produced by `tools/kernel-recover/recover_loader.py`; it is proprietary and therefore **not in git** — §6.1 | no — device RAM |
| 2 | `rkflashtool L < rk29usbplug.dec.bin` | load the **USB loader** ("SPL") — `rk29usbplug.dec.bin`, 56 204 B, SHA-256 `4eb4e884…` (`E-163`, `E-218`) | no — device RAM |
| 3 | `rkflashtool M 0x60408000 <len> < kernel.bin` | write our kernel image into SDRAM at the handover address (`E-023`); the address is absolute, the tool subtracts the base (`E-217`) | no — device RAM |
| 4 | `rkflashtool B <krnl_addr> <parm_addr>` | jump to it. **What the second address has to point at is the one question this brief cannot answer by itself** — §6.3 | no |

Optional, and the point of the next wave: a fifth step,

| 5 | `rkflashtool M 0x6BE00000 38680 <the container>` | put this board's own waveform container into the EBC window, exactly where the factory loader puts it (`E-210`, `E-213`) | no — device RAM |

which would give our kernel the waveform that the factory loader normally
stages for it — and which a RAM boot through `rkflashtool` does **not** stage
on its own, because that step belongs to the factory loader's `WAV_ADDR:`
handler, not to `rkflashtool`.

### 3.1 ⚠️ The file in the tree is not one of these two

`research/factory-firmware/extracted/carved/rockchip_usbplug_loader.bin`
(131 072 B, SHA-256 `669809e1…`) is what `extract_firmware.py` carves at the
**container** level: the raw **encrypted** BOOT section, starting with the
RKFW `BOOTf` entry header. It contains **none** of the loader's own SDK
strings — zero hits for `Micron row=…`, `AccessTime = …`, `rk29usbplug` —
while the decrypted blob has all of them (`E-218`). Handing it to `L` would
send the ROM 128 KiB of ciphertext.

## 4. Why it cannot brick the book

The failure catalogue (`docs/flashing/IRREVERSIBLE-FAILURES.md`) lists six
ways to lose the flash and the loader (F1–F6) and six ways to lose the panel
(P1–P6). Against the four verbs above:

* **No flash write exists in the sequence.** F1 (erasing the ID block), F2
  (rewriting the partition layout), F4 (a wrong parameter block), F5 (NAND
  wear) are all impossible — the verbs that would do them (`e`, `w`, `j`, `P`)
  are not in the sequence.
* **The DDR init is the factory's own**, for this SoC — `E-092` (this board's
  DRAM is a 2 Gbit DDR3 part, 256 MiB) and the loader's own live banner in
  `E-205` (`Loader DDR Init Version 2.06`, `DDR3 … size=256MB`). F3 — a DDR init
  blob written for the wrong part, which can hang the DDR controller and stress
  the DRAM — is therefore mitigated by construction, and the catalogue's §3.2
  says the same; the blob is hash-pinned before it is ever used (§6.1).
* **The parameter block is the device's own.** It is read with `rkflashtool p`
  (read-only) and comes back in the vendor's `PARM` + u32-length + text form
  (`E-053`) — the same block the factory bootloader parses. It goes into
  device RAM, never into flash, so F4 cannot happen. *Which* address it has to
  sit at, and whether the loader wants the block itself or the ATAG pointer,
  is §6.3.
* **The panel is not touched.** The driver's safe state refuses a refresh when
  no waveform is available (P2), and step 5 is optional. P1, P3–P6 are the
  panel's own failure modes and do not arise from a kernel that does not drive
  the panel.
* **The recovery is a power cycle.** The board always boots the factory
  loader, because the factory loader is still what is in flash. If our kernel
  hangs, the book hangs until someone holds the power button — a soft failure,
  with no data to restore.

What is left is not data loss but **time and stress**: a hung kernel needs a
power cycle, and repeated DDR-init attempts stress the DRAM. That is why the
recommendation is a *single, scripted, one-shot* experiment and not a loop.

## 5. What it buys

**Our own ARMv7-A kernel, running on the board, on the first try.** Concretely:

* the handover the factory loader performs is exercised against *our* kernel
  rather than the factory's — which is the first thing option A has to prove;
* the kernel that already works in QEMU (`scripts/run-qemu-smoke.sh` boots it
  on `cortex-a8-realview`, drives the panel with the board's own waveform
  container and prints the factory's 28 register writes) would run on the real
  board, where the addresses are the real ones;
* every assumption the QEMU model cannot check — the real SDRAM map, the real
  EBC window at `0x6BE00000`, the real UART — becomes a measurement.

## 6. What has to be built before the experiment

The kernel is **not** ready for it today. Four items below: three are work —
two in the firmware, one in the artefact pipeline — and the fourth is a decision
to be taken *before* the run, not during it. Everything is verifiable in QEMU
first.

1. **Pin the two loader payloads.** The carve already exists —
   `tools/kernel-recover/recover_loader.py` writes both the DDR initialiser and
   the USB loader, and their SHA-256 are known (`E-218`). What is missing is
   the *recipe*: the exact command, the two hashes, and the statement that
   these are the files `l` and `L` take (and that the carved
   `rockchip_usbplug_loader.bin` is not one of them). The blobs are
   proprietary, so they stay out of git — the recipe is the artefact
   (`research/eink/artifacts/README.md` is the model). **The DDR init must be
   the one for this SoC** (F3): a DDR init written for the wrong die can hang
   the DDR controller and stress the DRAM.
2. **A linker script for the board.** The kernel links for QEMU, whose RAM
   starts at `0` (`firmware/kernel/linker/qemu.ld`); on the board the handover
   address is `0x60408000` (`E-023`) and the kernel-visible System RAM runs
   `0x60000000`–`0x6BDFFFFF` — **190 MiB**, the board's own `/proc/iomem`
   line (`E-182`), out of a 256 MiB DDR3 part (`E-092`). The board's script is
   a small, testable addition: the QEMU script stays as it is, and the gate
   can check that the board script places the vector table at the right
   address. One consequence is worth naming: the image must stop **below**
   `0x6BDFFFFF`, because the space above it is the carve-out that holds the
   waveform container (`ebc buf` at `0x6BE00000`, `E-210`, `E-213`) — an image
   that ran past it would overwrite the waveform it is about to use.
3. **The handover — and one question that only the loader's bytes can
   answer.** The kernel must not depend on the factory's `ANDROID!` bootimg:
   it is jumped to directly, with a second address in hand. **What that second
   address must point at is open:** a **parameter block** (which we would have
   to put into SDRAM ourselves, at an address we choose) or the **ATAG
   pointer** the loader hands over in `r2`. The two are not the same address
   — `E-022`'s `0x60000800` is the *ATAG block*, which the factory bootloader
   builds itself. `E-029c` already records that the two sources disagree about
   the kernel load address (`PARMw KERNEL_IMG=0x60408000` against `RKAF
   krnl_addr=0x60008000`). The answer comes from the loader's own code, and it
   has to be closed **before** the run, not during it. On the kernel's side the
   requirement is the same either way: read the ATAG at `0x60000800` if it is
   there, and do not break when it is not.
4. **The waveform question.** Decided explicitly before the run, not during it:
   either step 5 above (we stage the container ourselves) or the panel stays
   untouched for the first boot (the driver already refuses a refresh without a
   waveform). The second is the safer first choice and loses nothing: the
   panel's behaviour with the container is already proven in QEMU (`E-212`).

## 7. The amendment the owner would sign

Proposed text for `AGENTS.md`, replacing the current blanket ban:

```text
- No destructive flashing: never invoke destructive `rkflashtool` verbs
  (`w`, `j`, `P`, `e`, `M`, `B`, `b`).

  **One exception, authorised by the owner on 2026-11-09:** a single RAM boot
  may use `l`, `L`, `M` and `B` — the DDR init and the USB loader into device
  RAM, the kernel image into device RAM, and the jump to it. Those four verbs
  write **no flash**; the board boots the factory loader again after a power
  cycle. The experiment is scripted and run once
  (`docs/flashing/RAM-BOOT-BRIEF.md`); `e`, `w`, `j`, `P` and `b` stay
  forbidden without exception.
```

Note that the exception is narrow on purpose: it names four verbs, for one
purpose, and leaves the five genuinely destructive ones untouched. `M` and `B`
are *in* the exception, because the experiment cannot happen without them.

## 8. Recommendation

**Authorise it.** The experiment writes nothing to flash, uses the factory's
own DDR init and USB loader, does not drive the panel, and is undone by a power
cycle. The alternative is that the project's first kernel on real hardware
stays unproven while every measurement of it is taken through a model of the
machine.

The order is: build the three work items of §6 (§6.1–§6.3), take the §6.4
decision, run the gate, then — with the owner present — run the experiment
**once**, with the panel left alone and the console watched.

---

## Sources

* `rkflashtool v6.1`'s own usage text (the four verbs and their arguments).
* `rkflashtool` 6.1's **source** — the SourceForge tarball, SHA-256
  `2bc0ec580caa790b0aee634388a9110a429baf4b93ff2c4fce3d9ab583f51339` — for
  what the tool really does with a payload, an address and a file argument
  (`E-217`).
* `research/kernel/LOADER-NAND-RECOVERY.md` — the four loader blobs, their
  SHA-256 and how they are decrypted (`E-218`).
* `docs/flashing/FLASHING-ROUTES.md` — the canonical verb table.
* `docs/flashing/IRREVERSIBLE-FAILURES.md` — F1–F6, P1–P6.
* `docs/development/HARDWARE-BRINGUP.md` — the route this brief corrects.
* ADR-0014 — why `B` is the milestone and why it needs the owner.
* `research/EVIDENCE-INDEX.md` — `E-022`, `E-023`, `E-029c`, `E-070`, `E-092`,
  `E-205`, `E-210`, `E-212`, `E-213`.
* `scripts/run-qemu-smoke.sh` — the QEMU gate the kernel already passes.
