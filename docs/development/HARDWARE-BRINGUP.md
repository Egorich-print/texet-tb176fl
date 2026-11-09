# Hardware Bring-up Plan — teXet TB-176FL

> ⚠️ **SoC correction (2026-11-03, teardown):** the SoC on this board is a **Rockchip
> RK2906** — `VERIFIED`, from the chip's top mark `Rockchip RK2906 APSB284 1347` —
> **not** an RK2918. RK2906 and RK2918 are different dies, so every address mined
> from the public RK2918 tree is *RK2918-flavoured* and unconfirmed for this board.
> The NAND is a **Micron 4 GB x8 MLC TSOP-48**, the DRAM is **256 MiB**, and the
> board carries `TX/RX/3.3V/GND` serial-console pads. Full evidence:
> `research/device/TEARDOWN-EVIDENCE.md`; index rows `E-002b`, `E-008b`, `E-029b`,
> `E-090`–`E-095`.

Safe, ordered. **No step that writes flash or changes partitioning may run before the
RAM-only boot path works.** Each such step is flagged `DESTRUCTIVE / NOT VERIFIED ON DEVICE`.

Source: `docs/MISSION-STATE.md` §6, `research/boot/BOOT-CHAIN.md`,
`research/boot/FLASHING-PROCEDURE.md`, `research/hardware/HARDWARE-UNKNOWNS.md`.

## Phase 0 — Preparation (read-only)

1. Acquire device, UART probe/pins, and the parts kit (logic analyser, USB cable, known-good PSU).
2. Inventory assets already on hand: SHA-256 of factory image (E-003), extracted partition map,
   `rockusb` driver (Win2000–Win7, x86/x64), Upgrade Tool 1.5, Russian manual PDF.
3. Set up a Windows or Linux PC for Rockchip tools (rockusb driver needs Win/Win7 era driver;
   no macOS driver in repo).
4. Confirm the UART leads are accessible at console `ttyS1` (115200n8n) — inspect PCB/ribbons.
   Capture with a 3.3 V UART adapter; **verify logic levels before connecting**.

## Phase 1 — Read-only on-stock (no writes)

5. Power device normally; capture full UART boot log to confirm `ttyS1` is wired and timing.
6. On the stock Android system (if bootable), collect read-only diagnostics over UART/adb:
   - `/proc/iomem`, `/proc/mtd`, `/sys/class/.../brightness`, input handlers.
   - `dmesg` for `rk29_gpio`, `rk29fb`, `rk29_ebc`, `papyrus`/`tps65185`, `8188eu`, `cyttsp`.
   - `/sys/kernel/debug/gpio`; battery/power_supply state.
   - E-Ink update traffic: capture SPI/I2C around a full and a partial refresh (logic analyser).
7. Probe the panel: read the waveform/LUT blob at `WAV_ADDR = 0x6be00000` (E-024) from RAM/initrd.
8. Decode the board file (likely `board-rk29sdk.c`) from `/system` or kernel source (Q-002).

Output of Phase 1 feeds SOC-REGISTER-MAP.md / GPIO-PINMAP.md and E-Ink findings. **No writes yet.**

## Phase 2 — RAM boot only (our firmware, no flash write)

9. Load `tb176fl-kernel` into RAM via Rockchip LOADER mode (non-destructive "ldr"):
   - MASKROM/LOADER downloads the usbplug, then our binary; linker script already targets
     `firmware/kernel/linker/qemu.ld`.
   - Confirm UART milestones 00..11 emit on the real device before any flash activity.
10. On success, capture real device timings and indices: which milestones, panics, reset reasons.
11. Only after a successful RAM-only boot: review whether the board address provisional
    (`RK29_UART0_BASE_PROVISIONAL = 0x11000000`) is right on this device; do not write any other
    register until confirmed (ADR 0009).

### The handover: the ATAG block at `0x60000800`

The kernel is **jumped to directly** — it is not booted from the factory's `ANDROID!`
image (ADR-0014) — and it comes up with a second address in hand. What the device's own
parameter block names is an **ATAG block** in RAM:

```text
ATAG=0x60000800
```

(`research/factory-firmware/extracted/parameter.txt:10`, `E-022`.) The loader builds that
block at run time, and its `ATAG_MEM` tag is the **only** way the kernel learns how much RAM
it has: the command line carries no `mem=` anywhere (`E-213b`).

**What the kernel reads** (`firmware/kernel/src/bootinfo.rs`):

| tag | number | what the kernel takes |
|---|---|---|
| `ATAG_CORE` | `0x54410001` | the flags and the name — reported, not acted on |
| `ATAG_MEM` | `0x54410002` | the RAM base and size — **the** memory window |
| `ATAG_CMDLINE` | `0x54410009` | the command line, a NUL-terminated string |
| `ATAG_NONE` | `0x00000000` | the end of the list |

The rules the parser enforces:

- **Every length is checked before it is used.** A tag whose `size` is below the header's
  eight bytes, or which runs past the end of the block, is a **fault**: the whole block is
  refused, not half-trusted.
- **Tags are 4-byte aligned.** The next tag starts at the next four-byte boundary, so a
  producer that counts the padding in its `size` field and one that does not are both read
  correctly. *(Whether this loader's `size` counts the padding is `UNKNOWN` — the block has
  never been read — so the parser accepts both rather than guessing.)*
- **A block that is not an ATAG list is not a crash.** The first tag must be `ATAG_NONE` or
  belong to the ATAG family (`0x5441_00xx`); anything else means there is no list there.

**The fallback policy — absence is not a fault.** A missing, foreign or malformed block must
never hang the boot. The kernel then uses the RAM window it was **compiled for** and says so
on the console:

| build | fallback window | why |
|---|---|---|
| board | `0x60000000` + 190 MiB (`0x0BE00000`) | the System RAM the board's own kernel was given (`E-181`, `E-182`). Conservative: the DDR part is 256 MiB, but the 66 MiB above `0x6BDFFFFF` are the board's own resources (`ebc buf`, `win1 buf`) and an unclaimed remainder whose use is `UNKNOWN` |
| QEMU model | `0x00000000` + 128 MiB | the model's own RAM (`-m 128`) |

The console line is in the boot log's own style:

```text
bootinfo: ram_base=0x60000000 ram_size=0x0be00000 source=atag atag_addr=0x60000800 cmdline=console=ttyS1,115200n8n …
bootinfo: ram_base=0x60000000 ram_size=0x0be00000 source=fallback reason=absent atag_addr=0x60000800
```

`source=atag` means the `ATAG_MEM` tag said so. `source=fallback` means the kernel fell back,
and `reason=` says why: `not-read` (this build does not read the block), `absent` (there is
no ATAG list there), `no-mem` (the list says nothing about memory) or `malformed:<what>`.

**The build selects the address**, exactly as the EBC window's address is selected: the
board's `0x60000800` in every build, and the model's stand-in `0x04080000` with the `qemu`
feature (the model's RAM starts at zero, so the board's address is not addressable there).
The read itself sits behind the `atag-block` feature, which is **off by default** — the
address belongs to the board, so a build that is not built *for* the board must not read it.

**What is still `UNKNOWN`:**

- **The block's contents have never been read.** It needs a loader-mode
  `rkflashtool m 0x60000800 512` — a device experiment that has not been run
  (`E-213b`; `research/boot/BOARD-RAM-EXTENT.md` §6). Until it is, the RAM size the loader
  *believes* in is unmeasured, and the 56 MiB above `0x6BDFFFFF` stays `UNKNOWN`.
- **Whether the loader hands over the ATAG pointer or a parameter block.**
  `rkflashtool B` takes two addresses and the tool does not define the second one
  (`docs/flashing/RAM-BOOT-BRIEF.md` §2 and §6.3). That is a question about the **loader**,
  not about the kernel: the kernel's requirement is the same either way — read the ATAG at
  `0x60000800` if one is there, and do not break when there is none.

## Phase 3 — Read flash safely (dump, not modify)

12. From MASKROM/LOADER mode, **dump** (read) kernel/boot/recovery/backup partitions to host
    with the Rockchip tool; store with SHA-256. Back up the full NAND dump.
13. Compare against `research/factory-firmware/extracted/MANIFEST.json` (offsets/hashes) to detect
    factory revisions; document any difference.

## Phase 4 — DESTRUCTIVE operations (gated, last)

Every step below writes to flash or wipes state. Run only after Phases 0–3 pass, with a verified
flash dump and a known-good image at hand.

- `VENDOR-ONLY — DO NOT RUN (NOT VERIFIED ON DEVICE)`: the stock flow
  "Erase IDB" + "Upgrade" with the vendor updater (`teXet FW updater.exe`).
  This is vendor-owned, runs only on Windows with the `rockusb` driver, and is
  never executed by this project. Repeat only if a factory reset is truly needed.
- `DESTRUCTIVE / NOT VERIFIED ON DEVICE`: Repartition NAND or change mtdparts.
- `DESTRUCTIVE / NOT VERIFIED ON DEVICE`: Flash our kernel into the `kernel` partition.
- `DESTRUCTIVE / NOT VERIFIED ON DEVICE`: Any register write to RK2918 peripherals (GPIO, I2C,
  SPI, EBC, VPU) before ADDR is verified.
- `DESTRUCTIVE / NOT VERIFIED ON DEVICE`: Write waveform/LUT to SPI flash.
- `DESTRUCTIVE / NOT VERIFIED ON DEVICE`: Wipe `userdata`/`user`/`cache`.

## Stop conditions

- Any sign of voltage/clock anomaly, smoke, reset loop, or unresponsive UART/USB.
- If a flash dump does not match MANIFEST after a read (read path suspect); stop and reassess.
- If UART does not show milestones in order (vector-table/trampoline issue on real silicon).

## Cross-ref

`docs/hardware/HARDWARE-UNKNOWNS.md`, `docs/research/BOOT-CHAIN.md`, `docs/development/BUILD.md`.

---

## macOS / Linux: the vendor tools are Windows-only, but there is a read-only path

The vendor archive ships a **Windows** updater (`teXet FW updater.exe`) plus
`rockusb` drivers. On macOS there is no driver for the `rockusb` class — but
**Rockchip's own `rockchip-tools` v6.1** is available on macOS through
Homebrew and speaks the same protocol:

```bash
brew install rockchip-tools      # provides rkflashtool, rkparameters, ...
```

`rkflashtool` is the modern (Linux/macOS) successor to the Windows
`RKDevTool` / `Upgrade_Tool`. Its command set, with the read-only subset
marked:

| Command | Effect | |
|---|---|---|
| `rkflashtool v` | **read the chip version / chip id** | read-only |
| `rkflashtool n` | **read NAND flash info** (type, size, geometry) | read-only |
| `rkflashtool p > param.txt` | **fetch the device's own parameter block** | read-only |
| `rkflashtool r <partname> > out.bin` | **read a flash partition by name** | read-only |
| `rkflashtool r <offset> <nsectors> > out.bin` | read raw flash | read-only |
| `rkflashtool i <offset> <nsectors> > out.bin` | read ID blocks | read-only |
| `rkflashtool m <offset> <nbytes> > out.bin` | read SDRAM | read-only |
| `rkflashtool l < ddr.bin` / `L < loader.bin` | load DDR init / USB loader (MASK ROM mode) — the payload arrives on **stdin**, not as an argument (`E-217`) | **enters loader mode** — needed before the reads above |
| (destructive set: `w`,`j`,`P`,`e`,`M`,`B`,`b`) | write / erase / exec / reboot | **FORBIDDEN** — see canonical table in `docs/flashing/FLASHING-ROUTES.md` |

> ⚠️ There is **no "list devices" verb** in this tool. `l` is *load DDR init*;
> the device list is an internal step of every command that talks to a board.
> The usage text's `rkflashtool l <file` is also misleading in v6.1: a filename
> argument makes the tool print its usage and exit — the payload is redirected
> into stdin (`E-217`).

### The first commands to run on the device

Everything above that resolves a currently-`UNKNOWN` item is read-only:

```bash
rkflashtool v                       # -> the CHIP ID. This is the single
                                    #    command that settles RK29xx vs RK2918
                                    #    (MISSION-002 criterion 1).
rkflashtool n                       # -> NAND type, size, geometry
                                    #    (criterion 3: physical NAND part).
rkflashtool p > device-param.txt    # -> the device's OWN parameter block:
                                    #    compare it against the factory one
                                    #    (research/factory-firmware/extracted/
                                    #    parameter.txt). A difference means the
                                    #    shipped mtdparts differs from the
                                    #    factory template.
rkflashtool r system > system.bin   # -> a partition for offline analysis
```

**Order matters.** `v`, `n`, `p` and `r` need the device in **loader mode**,
which means entering MASK ROM (hardware) or LOADER mode and running
`rkflashtool l < ddr.bin` / `L < loader.bin` first. The USB loader is the
**decrypted** `rk29usbplug` blob (56 204 B, SHA-256 `4eb4e884…`) and the DDR
init the decrypted `RK29XX_DDR_USB_V2.0` blob (3 840 B, SHA-256 `da2a4aa3…`)
— both are outputs of `tools/kernel-recover/recover_loader.py` and, being
proprietary, are not in git (`E-218`). The file carved by
`extract_firmware.py` (`research/factory-firmware/extracted/carved/rockchip_usbplug_loader.bin`)
is the **encrypted** BOOT section and must not be used for `L`.

> ⚠️ **Never run the destructive half.** The set is defined once, in the
> canonical destructive-verbs table in `docs/flashing/FLASHING-ROUTES.md`
> (`w`,`j`,`P`,`e`,`M`,`B`,`b`); all of them modify the device.
>
> ⚠️ **The RAM-boot path is therefore *not* the first experiment.**
> A RAM boot is `l`/`L` (DDR init and USB loader into device RAM), then `M`
> (**write** SDRAM — the kernel image has to be *put* into RAM before it can be
> jumped to; `m` only *reads* SDRAM), then `B` (exec from SDRAM). It would be
> non-destructive to the *flash*, but `M` and `B` are on the forbidden list —
> in `AGENTS.md` itself and in the canonical table — so they are not available
> here. **The first attempt is loader-mode entry (`l`/`L`, gated behind human
> approval) plus read-only collection** (`v`, `n`, `p`, `r`, `i`, `m`), which is
> the work this repository has already done.
>
> Executing our own kernel needs `M` and `B`, and therefore needs an **explicit
> amendment to `AGENTS.md` by the owner** — see ADR-0014 and
> `docs/flashing/RAM-BOOT-BRIEF.md`. Until that amendment exists, a RAM boot
> stays a *planned* milestone, not an attempt.

### Status on this host (2026-11-03)

*(2026-11-03, superseded 2026-11-04.)* The device was reported connected but
**never enumerated**: `rkflashtool l` reported `cannot open device`,
`ioreg -p IOUSB` showed only the Netac SSD's own bridge, and `adb devices` was
empty.

**2026-11-04 — the USB route is open.** The book's port *is* data-capable: put it
into recovery (hold "enter main menu" while plugging USB) and plug it
**directly** into the Mac. It then enumerates as `teXet` (Rockchip VID 0x0BB4,
`ro.product.usbfactory=teXet` in the factory image) and `adb devices` lists it
as `0123456789ABCDEF  recovery`. Two traps, both measured: **a USB 2.0 hub
breaks it** (the adb handshake never completes and the device flaps), and the
**recovery adbd only stays up ~10-20 s** before the link drops to `offline` — so
`scripts/adb-snapshot.py` asks for everything in one `adb shell` invocation and
retries on every re-plug. Nothing was written to any device.

### Why `rkflashtool` does *not* see this book

`rkflashtool` matches the Rockchip **MASKROM/LOADER** interfaces: VID `0x2207`
with PIDs `0x330a/0x330c/0x330d/0x330e/0x330f/0x3507/0x350a`. The teXet in
recovery mode presents the **Android/recovery gadget** instead — VID `0x0BB4`,
product `teXet` — so `rkflashtool v` answers `cannot open device` even while
`adb` talks to the device happily. The two tools are not interchangeable here:

| route | works on this book? | why |
|---|---|---|
| `rkflashtool v` / `n` / `p` / `r` | **yes, in LOADER mode** | the Rockchip LOADER interface (VID `0x2207`) is what `rkflashtool` talks to; it is *not* the same thing as the Android/recovery gadget below |
| `adb shell` in recovery | **yes** | the recovery adbd is a full userspace |
| USB-serial console pads | **yes — VERIFIED 2026-11-09** | the live factory boot log (`research/boot/live/factory-boot-20261109.txt`), `E-225` |

To use `rkflashtool` one would have to get the book into true MASKROM (the
vendor manual's "Erase IDB" step), which is a destructive operation and out of
scope for a read-only pass.

### The two-minute checklist for the owner

1. **Unplug** the book's USB cable from the Mac (no hub in the path).
2. **Hold** the chassis button "enter main menu" — do not release it yet.
3. **Plug** the USB cable into the Mac directly (a USB-C port with a *data*
   adapter is fine; a charge-only adapter is not — check that the book charges
   *and* that it enumerates).
4. **Release** the button.
5. If nothing happened, unplug and repeat once or twice — every plug-in opens a
   fresh recovery window.

Meanwhile, on the host:

```bash
scripts/adb-snapshot.py            # waits, then snapshots 40 read-only probes
scripts/uart-console.sh            # optional: capture the UART pads at 115200
```

### UART pads: what is known and what is not

> **2026-11-09 — the pads ARE the console (`E-225`).** The section below is
> kept as the record of how it looked before the pads were wired to a CH341A
> and a capture was actually run. A power cycle with
> `scripts/uart-capture.py` recording `/dev/cu.wchusbserial10` returned
> **21 331 bytes**: the DDR-init blob, the loader's banner
> (`wav_addr = 6be00000`, `start_linux=====159310`,
> `837315 Starting kernel...@0x60408000`), the factory kernel's banner
> (`Linux version 2.6.32.27`, `Machine: RK29board`) and Android's own
> `init:` lines. The log is stored as
> `research/boot/live/factory-boot-20261109.txt`. The loader prints on
> **ttyS1** — the port `console=ttyS1,115200n8n` names and the port whose
> register map was read out of the loader's own code (`E-223`). The pads are
> the console, and the "maybe Bluetooth UART" worry below is retired.
> The earlier "0 bytes back" runs failed for a mundane reason: nothing was
> driving the adapter's RX, or the adapter was not attached to the pads at
> all.

The board carries four gold test pads silkscreened `TX`, `RX`, `3.3V`, `GND`.
They are the right idea, but **no signal has ever appeared on them**:


* 4 power cycles × 7 baud rates (115200/230400/57600/38400/9600/19200/76800),
  with markers and console commands sent — **0 bytes back**, not even the echo
  of our own marker;
* the SoC-side pin names say the factory console is **UART1**: TX = **GPIO2a5 (`uart1sout`)**, RX = **GPIO2a4 (`uart1sin`)**,
  and the recovery image's board init hands **UART0 and UART2 to Bluetooth**
  (BCM4329) — the pads sit in the RF corner of the board, next to `ANT`/`EARF`
  and the coax pigtail, so they may well carry the **Bluetooth** UART rather
  than the console (`E-101`, `E-102`, `research/eink/EBC-PANEL-INTERFACE.md`).

So the UART pads are a *candidate* console, not a proven one. The ADB route is
the one that is proven to deliver.

### macOS serial gotchas (both measured, both cost time)

* `stty` **silently refuses** to change the baud rate of an FTDI node — it stays
  at the FTDI default of 9600. Configure the port through `termios` instead;
  `scripts/uart-console.sh` does that.
* `/dev/tty.*` (dial-in) **blocks in `open()`** waiting for carrier detect,
  which a UART never asserts. Always open `/dev/cu.*` (callout).

---

## Unattended detection: `scripts/device-watch.sh`

The owner reported the device connected, but it never enumerated on the host
(only the Netac SSD's USB bridge was present; `rkflashtool l` said
`cannot open device`; `adb devices` was empty; a full LAN sweep and mDNS found
nothing). Rather than poll by hand, the repository carries a watcher:

```bash
scripts/device-watch.sh            # poll every 20 s
scripts/device-watch.sh --once     # single check
```

When a Rockchip device appears it immediately runs the **read-only** probes —
`rkflashtool v` (chip id), `n` (NAND info), `p` (the device's own parameter
block), `r <part>` (partition reads) — and, if ADB is reachable, collects
`/proc/cpuinfo`, `/proc/meminfo`, `/proc/mtd`, `/proc/partitions`,
**`/proc/iomem`**, the device-tree model, the backlight sysfs and the
E-Ink-related `dmesg` lines.

Results land in `research/device/`. The text reports are committed as
evidence; the raw partition dumps are not (they are large binary blobs of the
device's flash).

> The watcher **never** invokes the destructive set of `rkflashtool`
> (canonical table in `docs/flashing/FLASHING-ROUTES.md`: `w`,`j`,`P`,`e`,`M`,
> `B`,`b`). Nothing is written to the device and no flash operation is
> attempted.
