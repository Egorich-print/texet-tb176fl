# LOADER-ENTRY — entering the Rockchip loader without hands

**Date:** 2026-11-08 · **Board:** teXet TB-176FL (Rockchip RK2906) ·
**Method:** static disassembly of the factory kernel (`kernel_0.Image`,
base `0xc0408000`, capstone 5.0.7) **plus** one live session on the running
board · **Evidence:** `E-205`, `E-206`

---

## 0. The short answer

**The book can be put into the Rockchip LOADER mode by a single command on
the running board — no hands, no power cycle, no unplugging:**

```sh
reboot bootloader
```

typed at the root shell on the UART console (or over ADB). The kernel
interprets the *string* `"bootloader"`, writes two registers, and resets the
SoC into USB-boot mode; the Mac then sees a Rockchip device and
`rkflashtool` answers.

Until 2026-11-08 the project's only route into the loader was a **physical
one** — hold the "enter main menu" key, plug the micro-USB, wait three
seconds (`research/device/BRING-UP-RUNBOOK.md` §1, `H-012`). That route
needs a hand and a person. **This one does not**, and it was found by
reading the kernel rather than by guessing.

---

## 1. The mechanism, instruction by instruction

### 1.1 The reboot syscall takes a string

`sys_reboot` at `0xC0466D4C` is **not** the stock three-argument
`reboot(2)`. It takes **four**:

```c
SYSCALL_DEFINE4(reboot, int, magic1, int, magic2, unsigned int, cmd,
                char __user *, cmd_str)
```

The fourth argument is the userspace pointer to a command string. The
disassembly:

```
c0466d4c  push   {r4, r5, r6, r7, lr}
c0466d50  mov    r5, r0            ; magic1
c0466d5c  mov    r6, r1            ; magic2
c0466d60  mov    r4, r2            ; cmd
c0466d64  mov    r7, r3            ; cmd_str  <- the 4th argument
...
c0466dd0  ldr    r3, [pc, #0x180]  ; 0x45584543 = LINUX_REBOOT_CMD_KEXEC
c0466e04  ldr    r3, [pc, #0x154]  ; 0xa1b2c3d4 = LINUX_REBOOT_CMD_RESTART2
c0466e0c  beq    0xc0466ea4        ; -> the string path
...
c0466ea4  mov    r2, sp
c0466eb4  adds   r3, r7, #1        ; cmd_str + 1
c0466ec8  add    r6, sp, #8
c0466ecc  mov    r1, r7            ; src = the user pointer
c0466ed0  mov    r0, r6            ; dst = a 256-byte stack buffer
c0466ed4  mov    r2, #0xff
c0466ed8  bl     0xc057af40        ; __strncpy_from_user
c0466ef0  ...
c0466f04  str    r6, [sp]          ; the copied string
c0466f10  bl     0xc0466ce4        ; kernel_restart(cmd_str)
```

So the string reaches the kernel **only** with `cmd == 0xA1B2C3D4`
(`LINUX_REBOOT_CMD_RESTART2`) — and the stock `reboot` binary of this
Android build does exactly that, because the live console shows the kernel
receiving it (`§2`).

### 1.2 The string is compared against four targets

`kernel_restart` → `machine_restart` → `arm_machine_restart` (`0xC0431DE8`)
→ **`rk29_arch_reset`** (`0xC0441F80`). That function compares the command
string with **four** literals:

```
c0441f8c  mov    r0, r4
c0441f90  ldr    r1, [pc, #0x310]  ; -> 0xc08658e9  "loader"
c0441f94  bl     0xc058056c        ; strcmp
c0441fa0  mov    r0, r4
c0441fa4  ldr    r1, [pc, #0x300]  ; -> 0xc0861c38  "bootloader"
c0441fa8  bl     0xc058056c        ; strcmp
c0441fc0  mov    r0, r4
c0441fc4  ldr    r1, [pc, #0x2e8]  ; -> 0xc086f234  "recovery"
c0441fe8  mov    r0, r4
c0441fec  ldr    r1, [pc, #0x2cc]  ; -> 0xc088b804  "charge"
```

* `"loader"` and `"bootloader"` → **the same branch** (`0xc0441fb4`): the
  USB-boot mode.
* `"recovery"` → the recovery branch (`r3 = 2`).
* `"charge"` → the charge branch (`r3 = 3`).
* **anything else** → `r3 = 6` as well (`0xc0442018`), i.e. *also* USB-boot.

### 1.3 The two registers that do it

The USB-boot branch loads a magic value and a mode number, then writes both
into always-on registers before the SoC reset:

```
c0441fb4  mov    r3, #6                     ; mode = 6 (USB boot)
c0441fb8  ldr    r1, [pc, #0x2f0]            ; 0x1888aaff
c0441fdc  ldr    r2, [pc, #0x2d8]            ; 0xfef031cc
c0441fe0  str    r1, [r2]                   ; 0xFEF031CC <- 0x1888AAFF
...
c044201c  ldr    r2, [pc, #0x2a4]            ; 0xfed08fff
c0442020  str    r3, [r2, #-0xf23]           ; 0xFED000DC <- 6
c0442024  cpsid  i
c0442028  cpsid  f
```

* **`0xFEF031CC ← 0x1888AAFF`** — the boot/reboot reason register of the
  always-on PMIC domain.
* **`0xFED000DC ← 6`** — the **CRU boot-mode register** (`CRU_BASE` is
  `0xFED00000`; this is the field the ROM reads to decide "boot from USB").

After that the function gates the clocks, stops the PLL and jumps to the
reset trampoline (`0xC0442288`–`0xC04422A0`), so the SoC restarts *with the
boot-mode flag set* — and the ROM enumerates it as a Rockchip USB device.

The `"recovery"` branch is the same mechanism with a different pair
(`0xFEF031CC ← 0x5242C303`, mode `2`), and the board **has** a `recovery`
partition (`mtdparts`).

---

## 2. The live session (2026-11-08)

The book was awake, on USB power, with the root shell on the UART console.
One command was sent:

```
reboot bootloader
```

and the board answered **on its own console**:

```
[ 1291.897742] RESTART_DEBUG : sys_reboot->459->cmd=a1b2c3d4 args=bootloader
[ 1291.904565] RESTART_DEBUG : kernel_restart->324->cmd=bootloader
[ 1291.912890] rknand_buffer_shutdown pWriteQueue->count = 1!!
[ 1291.923988] FtlCacheWriteBack
[ 1291.944373] rknand_buffer_reboot_prepare exit!!
[ 1291.954047] shutdown...done
[ 1292.137948] drv_exit : gpu clk_disable... done!
[ 1292.196893] >>>>>> rk29_backlight_shutdown
[ 1292.513766] Restarting system with command 'bootloader'.
[ 1292.519095] RESTART_DEBUG : arch/arm/kernel/process.c->machine_restart->225->cmd=bootloader reboot_mode=h
[ 1292.528667] RESTART_DEBUG : arch/arm/kernel/process.c->arm_machine_restart->103->mode=0 cmd=bootloader
[ 1292.538287] RESTART_DEBUG : arch/arm/mach-rk29/include/mach/system.h->arch_reset->34->mode=
Loader DDR Init Version 2.06
RSLR=0x0 RDGR=0x5A
DDR3
bus width=16 col=10 bank=8 row=14 CS=1
size=256MB
OUT
BUILD=====9
Loader flag is ture
F:32 1061 2 1 24
GetRemapTbl flag = 0
OK! 80475
unsigned!
SecureBootEn = 0
Boot ver: 2013-03-08#2.37
wav_addr = 6be00000
OtpBlk 7fe 7ff
OtpBlk 7fe 7ff
wav = 9714
Start RockUsb...
GetRemapTbl flag = 1
 2466201 UsbConnected
```

The first four lines are the kernel's own `RESTART_DEBUG` trace — they
confirm the whole chain of §1 **from the board's side**: the syscall
received `cmd=a1b2c3d4` with `args=bootloader`, and `arch_reset` ran with
`cmd=bootloader`.

The rest is the **loader**: it re-initialises the DDR (`size=256MB` — the
DRAM is remapped to `0x60000000` for the kernel), reads the OTP blocks, and
announces `Start RockUsb... / UsbConnected`.

On the Mac, the USB device changed from the Android gadget
(`teXet`, `0x0BBC:0x0C02`) to the Rockchip loader, and the vendor tool
answered at once:

```
$ rkflashtool v
rkflashtool: info: Detected RK2918...
rkflashtool: info: interface claimed
rkflashtool: info: chip version: 290X-2010.10.01-V100
```

### 2.1 What the loader reported

| command | result | compared with 2026-11-04 |
|---|---|---|
| `rkflashtool v` | `chip version: 290X-2010.10.01-V100` | identical (`E-148`) |
| `rkflashtool n` | Flash ID `2c 68 04 4a a9`, Micron, **4096 MB**, block 1024 KB, page 4 KB, ECC 24, access 30 ns | identical (`E-146`) |
| `rkflashtool p` | the device's own parameter block, **631 bytes** | byte-identical (`E-145`) |

The loader's own `OtpBlk 7fe 7ff` and `wav = 9714` reproduce the values
already in the boot logs (`research/device/uart/live/console-watch-20261108-160627-clean.log`
lines 49–51) and confirm `E-203`'s block pair and `E-194`'s reading of the
`wav` word (the **first u32 of the bytes the loader read** = `0x9714`, hex — 38 676 bytes).

---

## 3. What the loader can and cannot be asked for

The mission rules (§19.1) forbid the destructive verbs `w j P e M B b`; only
`v`, `n`, `p` and `r` may be used.

**Verified working (this session):**

| form | result |
|---|---|
| `rkflashtool r boot` | **16 MiB**, starting with the `ANDROID!` image header (`kernel_addr = 0x60408000`) — matches `part-boot-head.bin` |
| `rkflashtool r misc` | 4 MiB of zeros — matches `part-misc-head.bin` |
| `rkflashtool r user` | streams; **2.2 GB** were pulled before the session's loader was interrupted |
| `rkflashtool p` | the parameter block, 631 bytes |
| `rkflashtool n` | the NAND geometry |

**The raw-offset form works — it was mis-read as broken.** `rkflashtool r
<offset> <nsectors>` returns **real flash content**, and the proof is
*content*, not exit codes: a raw read at sector `0x2000` returns exactly
the `misc` partition's bytes (zeros) and one at `0x4000` returns exactly
the `kernel` partition's bytes — the `0,1,2,3,…` counter pattern that
`research/device/rkflashtool/part-kernel-head.bin` really begins with. The
"0 bytes" results that first suggested otherwise were **two processes
fighting for the USB interface** (`libusb: fatal: cannot claim interface`
in their stderr), not a broken path.

**But the OTP block is outside the loader's FTL map.** A *clean* raw read at
sector `0x7FE000` — the resolved OTP block (`E-203`) — returns **0 bytes**
on a healthy loader: its stderr shows a clean `interface claimed`, and the
loader had answered `v` with the chip version seconds earlier. That is
consistent with `E-203`: the FTL covers 1902 of the chip's 2048 blocks, and
the pair `0x7FE`/`0x7FF` is the **reserved system area** the loader reaches
through its own `FtlSetSysProtAddr` path — not through the host's read.

**⇒ the chip's last 4 MiB cannot be read by offset.** The remaining ways in
are the host's *ID-block* read (`rkflashtool i`), the loader's own SDRAM
read (`rkflashtool m`, aimed at `0x6BE00000` — where the loader has just
placed the container's header), or the `user` partition, which the MTD line
ends with `-@0x0024c000` ("the rest of the device").

### 3.1 The trap that cost this session

**A long transfer stalls, and an interrupted one wedges the loader.** A
`r user` streamed **1 848 819 712 bytes** (chip `0x49800000`–`0xB7B2C000`)
and then the device simply stopped sending; the host waited forever inside
`do_sync_bulk_transfer` (0 % CPU, `libusb` with no timeout), and killing
the process left the loader answering only `v`. The only recovery is a
**power cycle of the book** — and from that state `reboot bootloader` is
*not* available, because no Android is running any more.

So:

* read in **short chunks**, each its own `rkflashtool r` invocation, so no
  single transfer is long enough to stall;
* **never** interrupt a loader read;
* and if the loader stops answering, the book must be power-cycled.

---

## 4. How to leave the loader

The vendor tool's `b` verb ("reboot device") is **forbidden** by the
mission rules, like the rest of that set. The loader also has no "exit to
Android" command of its own — the ROM only comes out of USB-boot when the
boot-mode register is cleared, which happens on the next *normal* boot.

So: **power-cycle the book** (hold the power button). If the boot-mode flag
survives, the book comes straight back into the loader — which is fine,
because the next step needs the loader anyway.

---

## 5. Reproduction

```sh
# 1. the book is awake and the root shell is on the UART console
python3 scripts/uart-console-exec.py "reboot bootloader" --listen 30

# 2. the Mac now sees the Rockchip loader
rkflashtool v

# 3. read-only probing — never w j P e M B b
rkflashtool n
rkflashtool p > parameter-block.bin
rkflashtool r boot > part-boot.bin
```

The board's own console is the best witness: it prints the whole
`RESTART_DEBUG` chain and the loader's banner, so a successful entry is
visible even if the USB side misbehaves.

---

## 6. What this changes for the mission

1. **The loader is reachable on demand, unattended.** Every future question
   that only the loader can answer — the chip tail, the OTP pair, the
   parameter block, the partition heads — is now one command away instead of
   one owner's hands away.
2. **The `"recovery"` branch is a second door.** `reboot recovery` writes
   `0x5242C303` / mode `2` and the board boots its `recovery` partition —
   a *different* kernel, whose own behaviour is unknown to this project.
   That is a separate mission thread, and it is now reachable.
3. **The `charge` branch** (`r3 = 3`) is a third.
4. The `"loader"`/`"bootloader"`/default-equivalence also means that **any
   unrecognised reboot target** puts the board into USB-boot — a useful
   fallback and a useful thing to know before experimenting.
