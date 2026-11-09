# The live device — everything the root shell says

**Status: the console is a ROOT SHELL, not a log.** On 2026-11-08 a WCH CH341A
USB-TTL adapter on `/dev/cu.wchusbserial10` (115200 8N1) reached `ttyS1` and
answered `id` with `uid=0(root) gid=0(root)`. That single fact removes the
long-standing blocker "the board's `/proc/iomem` is unreadable", and it turns
the console from a *boot-log* route into an *inspection* route.

Everything below was read **live** from the book. The transcripts are in
`research/device/uart/live/` (device data, git-ignored by design); the
evidence rows live in `research/EVIDENCE-INDEX.md` as **E-180 … E-192**.

**Read-only by construction.** Only `cat`, `ls`, `dmesg`, `getevent`, `find`,
`strings`, `hexdump`, `dd if=`, `sendevent` and one `echo >` into a *printk
mask* were used. Nothing was written to flash; no `rkflashtool` write verb was
ever invoked.

---

## 1. How the shell was reached

| Step | Command | Result |
|---|---|---|
| Wake the console | send one `CR` | 4 bytes back: `# ` |
| Prove the identity | `id` | `uid=0(root) gid=0(root)` |
| Read a file | `cat /proc/cmdline` | the kernel command line |
| Batch it | `scripts/uart-console-session.py --commands-file …` | a transcript per batch |

The helper scripts (all new, all in `scripts/`):

| Script | What it does |
|---|---|
| `uart-console-watch.py` | captures the line; **writes the raw bytes to a separate `.raw` file** so the annotations can never corrupt the data |
| `uart-console-reconstruct.py` | strips the annotations back out of a capture, optionally splitting it per boot at the loader banner |
| `uart-console-deshuffle.py` | splits the **two writers** on one UART and merges several captures of the same boot |
| `uart-console-poke.py` | sends one byte / one CR and shows the answer |
| `uart-console-exec.py` | runs one command and prints the answer, `--raw` for hex |
| `uart-console-session.py` | runs a **batch** of commands, waits for the `# ` prompt, strips the echo, writes a transcript |

### 1.1 The console has *two* writers — this is why earlier captures looked shredded

`ttyS1` carries **both** `bootconsole [earlycon0]` and `console [ttyS1]`, so
every `printk` appears **twice** and the two copies interleave byte-wise. A
capture is therefore *not* a readable log until it is de-shuffled:
split on the kernel timestamps, keep the longer copy of each doubled message,
and merge several captures of the same boot. The de-shuffler recovered **494
messages** (2 ambiguous) from the 16:03 + 16:06 captures of one boot.

**Rule: never trust a raw `.log`; always run the de-shuffler first.**

### 1.2 BusyBox 1.11.1 quirks that cost time

`busybox od` has **no `-t`** and **no `-A`**; there is no `head`, no `uname`,
no `dd`-with-`od` pipeline as on a modern box. Use `busybox <applet>`.

---

## 2. `/proc/iomem` — the board's real peripheral map

Read verbatim (`root-shell-20261108-iomem.txt`):

```text
10104000-1010417f : hx280enc
10104200-10104393 : vdpu_io
1010c000-1010ffff : lcdc reg
  1010c000-1010ffff : rk29-fb
10114000-10117fff : ebc reg
  10114000-10117fff : rk29-ebc
10120000-10123fff : gpu_base
  10120000-10123fff : galcore register region
10180000-101bffff : usb20_otg
101c0000-101fffff : usb20_host
10214000-10217fff : rk29_sdmmc.0
10500000-10503fff : rk29xxnand
20018000-2001bfff : rk29-pl330.0
2002c000-2002cfff : rk29_i2c.0
20054000-20054fff : rk29_i2c.1
20058000-20058fff : rk29_i2c.2
2005c000-2005cfff : rk29_i2c.3
20060000-20060fff : rk29_serial.1
2006c000-2006ffff : rk29-adc
20070000-20073fff : rk29xx_spim.0
20074000-20077fff : rk29xx_spim.1
20078000-2007bfff : rk29-pl330.1
60000000-6bdfffff : System RAM
  60430000-608bdfff : Kernel text
  608e2000-611f7643 : Kernel data
6be00000-6befffff : ebc buf
6bf00000-6c7fffff : win1 buf
70000000-70000000 : gpu_mem
```

This **closes `Q-002`**: every peripheral base the project needed is now the
board's own statement, not an inference from an SDK tree.

| Peripheral | Base | Size | Note |
|---|---|---|---|
| EBC (E-Ink controller) | `0x10114000` | 16 KiB | IRQ 47 |
| LCDC / fb | `0x1010C000` | 16 KiB | IRQ 45 |
| GPU | `0x10120000` | 16 KiB | galcore |
| NAND controller | `0x10500000` | 16 KiB | |
| UART1 (**the console**) | `0x20060000` | 4 KiB | IRQ 67 |
| I²C 0–3 | `0x2002C000`, `0x20054000`, `0x20058000`, `0x2005C000` | 4 KiB | IRQ 72/73/74/75 |
| SPI master 0/1 | `0x20070000`, `0x20074000` | 16 KiB | |
| DMA (pl330) 0/1 | `0x20018000`, `0x20078000` | 16 KiB | |
| ADC | `0x2006C000` | 16 KiB | |
| USB OTG / host | `0x10180000` / `0x101C0000` | 128 KiB | |

### 2.1 The RAM is **190 MiB**, not 256 MiB

`System RAM 60000000-6bdfffff` is **exactly 190 MiB** (`0xBE00000` bytes). The
DDR part is 256 MiB (`Total Capability=256MB` in the loader's banner) — the
kernel simply gets a 190 MiB window and the rest is carved up:

```text
6be00000-6befffff : ebc buf    (1 MiB)
6bf00000-6c7fffff : win1 buf   (9 MiB)
70000000          : gpu_mem
```

**`0x60000000 + 190 MiB = 0x6BE00000` — the top of the kernel's RAM is exactly
the loader's `wav_addr`.** The loader stages the waveform in the memory *just
above* the kernel's window; the kernel then ioremaps that very window as
`ebc buf`. That is not a coincidence, and §6 explains why it is the whole
answer to the waveform question.

---

## 3. The CPU is a Cortex-A8 — the `[413fc082]` worry is gone

```text
Processor : ARMv7 Processor rev 2 (v7l)
CPU implementer : 0x41      CPU architecture: 7
CPU variant : 0x3           CPU part : 0xc08      CPU revision : 2
Hardware : RK29board
```

`CPU part 0xC08` + variant `0x3` + revision `2` = **Cortex-A8 r3p2**. The
`[413fc082]` in the interleaved banner was the ARM926EJ-S part number
appearing in the *bootloader*'s own banner, not the SoC's id. The project's
`armv7a-none-eabihf` target is correct.

Kernel: `Linux version 2.6.32.27` (`#1870 PREEMPT Thu Jan 23 10:16:11 CST 2014`).

---

## 4. The I²C bus map — the live truth, and a correction

```text
$ ls /sys/bus/i2c/devices
i2c-0   0-0051
i2c-1   1-0068   1-003d
i2c-2   2-0071
i2c-3   3-005b
```

| Live device | Part | What it is |
|---|---|---|
| `0-0051` | RTC | HYM8563 |
| `1-0068` | `0x68` | TPS65185 (the `papyrus` E-Ink power/VCOM driver) |
| `1-003d` | `0x3D` | the OEM's `encrypt` device (VCOM voltage ioctls) |
| `2-0071` | `0x71` | **the touch controller (CYTOPS)** |
| `3-005b` | `0x5B` | ACT8931 (charger / PMIC) |

**This corrects `E-169`/`E-170`:** the static table's "bus" column is the
*registration order*, not the kernel's `i2c-N`. The touch is on **i2c-2**, not
"I²C bus 1". The kernel itself says so in its suspend path:

```text
cytts_touch 2-0071: cytts_touch_suspend_early!
```

The TPS65185's chip id is now settled as well:

```text
papyrus: detected device with ID=65 (TPS65185r1p2)
```

`0x65` = the TPS65185 **r1p2** — this was `BLOCKED_HARDWARE` in `E-178`.

---

## 5. Touch, framebuffer, storage, power

### 5.1 Touch — the real axis ranges

```text
add device 2: /dev/input/event1
  name:     "cytts_touch"
  SYS: /devices/platform/rk29_i2c.2/i2c-2/2-0071/input/input1
  ABS (0003): 0030 value 0, min 0, max 255      (TOUCH_MAJOR)
              0032 value 0, min 0, max 15       (TOUCH_MINOR)
              0035 value 0, min 0, max 800      (POSITION_X)
              0036 value 0, min 0, max 600      (POSITION_Y)
              0039 value 0, min 0, max 2        (TRACKING_ID)
```

**800 × 600 landscape, slot-less protocol A, no `ABS_MT_SLOT`** — the touch
space is landscape while the panel is portrait, so a rotation exists between
the two (`crates/platform-rk29/src/touch.rs` already models it).

### 5.2 Framebuffer

```text
fb0: virtual_size 800,1200   modes "U:800x600p-0"   32 bpp
fb1: virtual_size 800,600    modes "U:800x600p-0"
```

The framebuffer is **landscape**; the panel is **portrait** — same fact as
above, seen from the other side.

### 5.3 Storage — the partition table the board actually runs

```text
$ cat /proc/mtd
mtd0: 00400000 "misc"      mtd1: 00800000 "kernel"    mtd2: 01000000 "boot"
mtd3: 01000000 "recovery"  mtd4: 0f000000 "backup"    mtd5: 07400000 "cache"
mtd6: 20000000 "userdata"  mtd7: 00400000 "kpanic"    mtd8: 10000000 "system"
mtd9: a4400000 "user"
```

* `user` = `0xA4400000` = **2628 MiB** (not the 5840 MiB that `E-150` claimed).
* The ten partitions together are `0xED800000` = **3800 MiB**, not 4096 — the
  physical part is 4 GB, the MTD layout exposes 3800 MiB of it.
* The layout in force comes from the **parameter block**, not from the
  `mtdparts=` line in `/proc/cmdline`; the two differ.

### 5.4 NAND — the ECC correction

Live, from the running kernel:

```text
No.1 FLASH INFO:2c 68 4 4a a9
randomizer = 2 , EccBits = 18 pSpec->pReadRetrial = 0
ATime: 32 ns AHB: 140 timming: 1061
FTL INFO:Version = 438,Date = 20130225
totalLogicBlkRaw  = 1902          startBlk = 156
```

**`EccBits = 18`**, but `rkflashtool n` on the same board reported
`ECC Bits: 24` (`E-146`). Two different drivers report the chip: the Rockchip
**USB loader**'s own table says 24, the **running kernel** says 18 — and the
kernel is the one that actually programs the part. `E-146` is corrected to
**18-bit ECC, as used by the running kernel**, with the loader's 24 recorded
as a second, different measurement.

The flash id `2c 68 4 4a a9` is the same part `rkflashtool` read
(`2c 68 04 4a a9`) — manufacturer `0x2C` = Micron, device `0x68`.

### 5.5 Power, front light, battery

```text
POWER_SUPPLY_NAME=battery   STATUS=Charging   HEALTH=Good
POWER_SUPPLY_VOLTAGE_NOW=4171        POWER_SUPPLY_CAPACITY=94
POWER_SUPPLY_TECHNOLOGY=Li-ion
POWER_SUPPLY_VOLTAGE_MAX_DESIGN=4200  POWER_SUPPLY_VOLTAGE_MIN_DESIGN=3550
rk28_bl: max_brightness 255, brightness 130, actual_brightness 129
```

The front light's ceiling is **255** at runtime (the static driver analysis
found 52 in the *driver's* table — two different numbers, the live one wins
for the sysfs contract).

---

## 6. The E-Ink driver — and **where the waveform actually comes from**

### 6.1 The device nodes

```text
/dev/ebc                       (261:0)     -> /sys/class/ebc_class/ebc
/sys/devices/platform/rk29-ebc.0/ebc_dbg
```

`ebc_dbg` is a **printk mask**, and it parses a **5-character** string
(`echo 11101 > …`), one digit per debug bit:

```text
gebc_dbg_lev = 3, gprint_dir_or_file = 0x1f
  bit0:bootani_dir   bit1:bufmanage_dir   bit2:dither_dir
  bit3:epdlut_dir    bit4:ebc_c
```

Writing `8` does **not** enable bit 3 (it parses the whole 5-char string, so
`8` yields `0x0`); writing `11111` yields `0x1f`.

### 6.2 A live repaint, frame by frame

```text
ebc ebc_empty_buf_get(195): enter ebc_empty_buf_get.
ebc ebc_empty_buf_get(207): temp_buf:6b000000 is busy.
ebc ebc_io_ctl(2307): rk29 ebc io ctl,cmd=28672; arg=0x469238e4;
                      temp_addr=0x0;temp_offset=0x41a00.
ebc ebc_add_to_dsp_buf_list(98): add to display buffer mode :3 dsp_buf_list num:0.
ebc ebc_clocks_enable(313): enter.
ebc ebc_power_set(798): ebc power ctl : power_status 1
ebc ebc_frame_start(1098): enter lut mode ebc_info->frame_total = 51.
ebc ebc_thread(1691): frame send end.
ebc ebc_buf_release(1711): temp_addr = 0x6b000000.
ebc ebc_power_set(798): ebc power ctl : power_status 0
ebc ebc_clocks_disable(367): enter.
```

* The live repaint ioctl is **`cmd = 28672 = 0x7000`** — *not* the
  `0x6004/0x6005/0x6006` the `epd.rk29board.so` disassembly suggested.
  The measured number wins; the `.so` reading needs a second look.
* The update is delivered as **51 frames** (`ebc_info->frame_total = 51`) in
  **"lut mode"**.
* The display buffer is the RAM window at **`0x6B000000`** (4 MiB below
  `ebc buf`).

### 6.3 **The waveform source — settled from the kernel's own code**

This is the section that changes the plan. The factory kernel was disassembled
at the instruction level (`System.map` → capstone), and the chain is complete:

```text
rk29_ebc_probe
  ├─ platform_get_resource_byname(…, "ebc buf")   -> res = 0x6BE00000, 1 MiB
  ├─ __arm_ioremap(0x6BE00000, 1 MiB)             -> ebc->ebc_buf
  ├─ get_lut_position()                           -> returns 1
  └─ epd_lut_from_nand_init(ebc->ebc_buf)         -> epd_lut_analying(ebc->ebc_buf)
```

`get_lut_position` is a four-instruction stub:

```text
c05a5500  mov r0, #1
c05a5504  bx  lr
```

**So the LUT is parsed out of the `ebc buf` RAM window at `0x6BE00000` — the
very address the bootloader prints as `wav_addr = 6be00000`.** The loader
stages the waveform in RAM; the kernel parses it there.

And the SPI alternative exists but is **dead on this board**:

```text
c05a40dc  bl  #0xc05a5500     ; get_lut_position() -> 1
c05a40e0  cmp r0, #0
c05a40e4  bne #0xc05a40f0     ; != 0  ->  NAND / ebc-buf path
c05a40e8  bl  #0xc05a1050     ; epd_lut_from_spi_init()   <- NOT taken
```

**⇒ `E-150`/`E-162`'s inference — "the waveform must be on a SPI NOR flash on
the unopened panel module" — is contradicted.** The SPI path is in the driver,
it reads the *same* container format, and this board never takes it.

### 6.4 The two LUT loaders, decoded

**`epd_lut_from_spi_init`** (never taken here, decoded for completeness):

```text
read 0x12 = 18 bytes from SPI offset 0
check bytes [8..12] == 'r','k','f',':','v'      ; the 'rkf:v' magic
check 100*byte[13] + 10*byte[15] + byte[17] == 5429
read u32 at SPI offset 0  -> size
kmalloc(size + 4); read `size` bytes from SPI offset 0 into it
epd_lut_analying(buffer)
```

**`epd_lut_analying`** — the shared validator:

```text
size = blob[0];            if (size > 0x40000) fail
crc  = blob[size];         if (crc32(blob[0..size]) != crc) -> "waveform crc err ..."
tag  = blob[0x1C..0x1F];   accept "Einks" or "OED"
256 iterations: blob[0x6D0 + 4*i] ^= seed[i & 1]      ; seed = 0xAA55AA55 / 0x55AA55AA
zip_init(blob + 0x6D0, 0x100)
```

**Every one of those rules is already implemented in this project's
`crates/platform-rk29/src/waveform.rs`** — `size ≤ 0x40000`, the CRC at
`+size`, the tag at `+0x1C`, the 256 weights at `+0x6D0`, and the checksum
`100*a + 10*b + c == 5429` over `blob[13]/[15]/[17]`. The project's parser is
now confirmed **at the instruction level of the factory kernel**, not merely
by agreement of outcomes.

One nuance worth recording: **`epd_lut_analying` does *not* check the
`rkf:v` magic** — only the SPI loader does. The NAND/`ebc buf` path accepts a
blob whose magic bytes are anything at all, as long as the size, the CRC and
the tag agree.

### 6.5 What is *still* open

The kernel tells us **where the waveform is parsed**, not **where the loader
fetched it from** — and the loader side has now been read too
(`research/kernel/WAVEFORM-SOURCE.md`, `E-194`):

* the loader's parameter block carries **`WAV_ADDR=0x6be00000`**, and the
  handler **guards** it (the address must lie in the `0x60000000`–`0x7FFFFFFF`
  SDRAM window — so it is a **RAM address**, not a size or a flag);
* it then performs **exactly two 512-byte reads** out of the NAND — one into
  `wav_addr`, one into `wav_addr + 0x40000` — with the source address
  **`block_id × unit`**, the block ids being **`0x7FE` / `0x7FF`** (the pair
  printed as `OtpBlk 7fe 7ff`);
* `wav = 9714` is simply the **first u32 of the bytes it read** (`0x9714` —
  the print is hex, so 38 676 bytes), which the loader never interprets;
* the loader's `mtdparts=` parsing is **not** on this path at all.

**⇒ the loader delivers 1 KiB, not the container.** The container's size field
may be up to `0x40000` bytes, so the kernel's own NAND path
(`epd_lut_from_nand_init`) is the only remaining candidate for it. What is
still unknown is the **absolute NAND offset** of the two reads — it depends on
`unit`, a `u16` in the loader's *runtime* NAND descriptor — and with it the
partition the OTP pair lives in. Candidates span the loader/parameter area,
the tails before **misc**/**kernel**/**boot**/**recovery**, the **backup** and
**cache** partitions, and the last 4 MiB of the chip.

> ⚠️ **Corrected 2026-11-09 (`E-213`):** the "**exactly two 512-byte reads**"
> of the bullet above and the "**1 KiB**" conclusion are **REJECTED** — a
> **unit misreading** of the loader's own length operand (`mov r3,#0x200` is a
> **sector count**, not a byte count). The loader stages **two contiguous
> 256 KiB chunks** (512 sectors each) at `wav_addr` and `wav_addr + 0x40000`,
> read from **two different NAND blocks** (`0x7FE` primary, `0x7FF` backup)
> with identical content — so the window holds the **complete container**, and
> the kernel's CRC over its 38 676 bytes matches (`E-210`). The **absolute
> NAND offset** of the two reads was settled in the meantime (`E-203`:
> `0xFFC00000` / `0xFFE00000`, the chip's last 4 MiB) and the container was
> read out of exactly there (`E-209`); the "only remaining candidate" clause
> is `REJECTED` (`E-202`). The "512 bytes" that remains in the record is the
> loader's USB verb `m` — 512 bytes per command — a **measurement**
> granularity, not the staging size. Detailed derivation:
> `research/kernel/LOADER-WINDOW-STAGING.md` §0, §3.

**How to settle it:** an `rkflashtool r` (read-only) of the candidate regions
checked against the container rule (`'rkf:v'` at +8, `'Einks'`/`'OED'` at
+0x1C, size at +0 ≤ `0x40000`; `scripts/scan-flash-waveform.py`), or a dump of
the loader's memory at `0x602b3780` while it runs.

---

## 7. USB, suspend and the front light

The book is on USB (it is charging), and the kernel knows it:

```text
shy act8931_i2c_probe..isLowBatteryAndnoUsb==0..
shy  rk29_bl_resume,  isConnectedUsb==1,,isIrqWake==0..
request_suspend_state: (on -> idle) at …
cytts_touch 2-0071: cytts_touch_suspend_early!
shy Cytts  cytts_touch_ts_suspend.. idle return...
=====> shy  rk29_bl_suspend  enter: RK29_PIN5_PD2 == 1
---------------usb is connect ,can't enter 0123456--------------------   (every 60 s)
```

The E-Ink driver **refuses to enter full suspend while USB is connected** (the
device falls back to *idle* instead), because a refresh in flight must not
lose the panel's power. The `RK29_PIN5_PD2` in those lines is **GPIO 186** —
the same pin the front light's "backlight ctr" and the panel's power line
share, exactly as the static analysis said (`E-175`).

---

## 8. What the live console changed, in one list

| # | Claim | Before | Now |
|---|---|---|---|
| 1 | Console | a log | **a root shell** |
| 2 | Peripheral map | inferred from an SDK tree | **the board's own `/proc/iomem`** |
| 3 | RAM | 256 MiB | **190 MiB** to the kernel (+ `ebc buf`, `win1 buf`) |
| 4 | CPU | "maybe ARMv5TE" | **Cortex-A8 r3p2** |
| 5 | Touch bus | "I²C bus 1" | **`2-0071` = i2c-2** |
| 6 | Touch axes | unknown | **800 × 600, slot-less** |
| 7 | NAND ECC | 24-bit | **18-bit** (the kernel's own number) |
| 8 | `user` partition | 5840 MiB | **2628 MiB** |
| 9 | TPS65185 id | garbled | **`0x65` = TPS65185 r1p2** |
| 10 | Repaint ioctl | `0x6004` | **`0x7000`**, 51 frames, "lut mode" |
| 11 | Waveform source | "a SPI flash on the panel module" | **RAM at `0x6BE00000`, staged by the loader** |
| 12 | Framebuffer | unknown | **800 × 600 landscape @ 32 bpp** |
