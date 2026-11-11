# Where the factory's VCOM voltage lives (2026-11-11)

**Question.** The factory's VCOM voltage is `UNKNOWN` (`E-252`, `E-264`). Can it
be recovered — offline, from the software, the containers, or the factory
firmware image — or does it exist only on the hardware? This note answers
**where the number lives**, not what it is: which artefact, if any, holds it,
and which artefacts are now *proved* not to.

**Answer.** The voltage is **not on the device**. It is not in the factory
kernel, not in the waveform container, not in the board configuration, not in
the parameter block, and not in the OEM's own user-space "VCOM test" program —
and that last one is the decisive proof, because it **is** in the factory image
and it can be read instruction by instruction. `libxrz.so`, at factory-image
offset **`0x2F73A40`**, exports
`Java_xrz_com_vcom_VcomtestActivity_startvcom` / `..._stopvcom`, which open
`/dev/io_enc` and issue **`ioctl(fd, 234, 2)`** and **`ioctl(fd, 234, 1)`** —
a **binary GPIO preset**, and **not one millivolt constant anywhere in the
library**. The only carrier of a voltage is the USB mass-storage gadget's
vendor SCSI CDB (`CDB[5] == 0xF3`, `mV = A×10 + B×1000`), pushed by the OEM's
**PC-side** program — which is **not in this tree**. ⇒ **nothing this
repository holds carries the number.** It exists in exactly three places that
could still be reached, and all three are hardware: the TPS65185's own
**held** VCOM registers (readable over I²C before writing — what
`firmware/kernel/src/vcom_hw.rs` already does), the **panel module's** own
flash (E Ink's published model puts it there), and the owner's **multimeter**
on the rail (`H-014`). Our **1500 mV** stays an explicitly unconfirmed default
(`research/eink/VCOM-MEASURED-VOLTAGE.md`).

**⇒ and there is a fourth constraint on the number — a band, not a place
(`E-304`).** E Ink's ED060 datasheet (§6.2 *"Panel DC characteristics"*)
states the common voltage as **−2.5 … −0.3 V**, typ **"Adjusted"** ⇒ the
panel's VCOM is **negative**, and any candidate must be a negative voltage
whose **magnitude** is **300 … 2500 mV**. The TPS65185's own amplifier spans
**0 … −5.11 V** (codes 0…511, units of 10 mV) — **wider** than the glass.
⇒ **a voltage the chip can hold is not a voltage the glass may be driven
with**, and a **measured rail** value can be outside the panel's band: the
meter reads the *chip's output*, not the panel's tolerance. ⇒ the
**panel-driving** build refuses any voltage outside **300 … 2500 mV**
(`firmware/kernel/src/vcom_hw.rs`, `scripts/build-board-image.sh`); the
measured number must be both *measured* **and** *in band*.

*Confidence vocabulary as in `research/EVIDENCE-INDEX.md`:* `VERIFIED`,
`CORROBORATED`, `INFERRED`, `HYPOTHESIS`, `UNKNOWN`, `BLOCKED_HARDWARE`,
`REJECTED`.

---

## 1. The one path that carries a voltage: the USB vendor CDB — `VERIFIED`

The factory kernel's TPS65185 driver (`papyrus`) writes the VCOM code in
exactly one place, `tps65185_vcom_set` (kernel **VA `0xC05AC424`**, file
`0x1A4424` of `research/device/rkflashtool/kernel-from-device.bin`; kernel VA =
file offset + `0xC0408000`). An **exhaustive direct-`BL` scan over every
halfword-aligned word of the 5 339 176-byte kernel** finds **exactly one**
caller:

```
tps65185_vcom_set      0xC05AC424  callers: [0xC06818FC]   (file 0x2798FC)
papyrus_set_vcom_voltage 0xC05ABC90  callers: [0xC05AC484] (file 0x1A4484)
```

That single caller is in the USB mass-storage gadget's `fsg_main_thread`. It
fires only on a vendor CDB opcode, and it *computes* the level from two
16-bit fields of the CDB:

```
c06818a8  ldrb  r3, [r4, #0xd9]   ; CDB[5]
c06818ac  cmp   r3, #0xf3         ; the vendor VCOM opcode
c06818b0  bne   0xc0681904
c06818d8  ldrh  sl, [r0]          ; A = u16 LE at CDB[6..7]
c06818dc  ldrh  r0, [sb]          ; B = u16 LE at CDB[8..9]
c06818e0  smulbb sl, sl, r3       ; A × 10      (r3 = #0xa   at 0xc06818cc)
c06818e8  smulbb r3, r0, r3       ; B × 1000    (r3 = #0x3e8 at 0xc06818e4)
c06818f0  add   sl, sl, r3
c06818f8  rsb   r0, sl, #0        ; the level, negated
c06818fc  bl    0xc05ac424        ; -> tps65185_vcom_set
```

`fsg+0xD4` **is** the SCSI command block: the CBW parser checks the signature
word `0x43425355` ("USBC") at `CBW+0` and copies `CBW+0x0F` into it. ⇒ **the
voltage is pushed by the OEM's PC-side tool**, over USB, at run time.
`VERIFIED` for the carrier; `INFERRED` for "the OEM's host-side tool is the
source" (the tool is not in this repository — §5).

The sink fixes the encoding, and it matches this project's own code exactly:

```
c05abc90  push  {r4, lr}
c05abc94  ldr   r4, [r0, #0x94]    ; the adapter's client struct
c05abc98  rsb   r0, r1, #0        ; level
c05abc9c  mov   r1, #0xa
c05abca0  bl    __divsi3           ; code = level / 10  (units of 10 mV)
c05abca4  ubfx  r3, r0, #8, #1     ; bit 8
c05abca8  strb  r0, [r4, #0xb]     ; VCOM1
c05abcac  strb  r3, [r4, #0xc]     ; VCOM2
```

1500 mV ⇒ code 150 ⇒ `VCOM1 = 0x96`, `VCOM2 = 0x40` (the factory's own
update bit; this code's bit 8 is clear) — byte for byte what
`crates/platform-rk29/src/vcom.rs` and `firmware/kernel/src/vcom_hw.rs`
program (`E-260`, `E-261`). ⇒ the *sink* is understood; the *source*
of the number is a PC-side program this tree does not contain. (The
project's candidate used to be 4700 mV — code 470, `VCOM1 = 0xD6` — and it
was **wrong**: outside the panel's own band, `E-304`.)

## 2. The device-side "VCOM test" is a GPIO preset, not a voltage — `VERIFIED`

The OEM shipped a user-space "VCOM test" activity. **Its JNI library is in the
factory image, complete, with its code** — the single most useful new fact of
this investigation, and it corrects an earlier statement in this repository
(§8).

| | |
|---|---|
| artefact | `libxrz.so` — ARM shared object, **6144 bytes** (`0x1800`) |
| where | `research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img`, offset **`0x2F73A40`** |
| sha256 | `71113edd776cd1da41ca34c0a78e18f4bcc6deb6ad8db67dbd721ea0ab5e4bbd` |
| same bytes | `research/factory-firmware/extracted/carved/elf_54.so` bytes `0x0000`–`0x17FF` (byte-identical) |
| recorded in | `research/factory-firmware/extracted/MANIFEST.json` → `arm_elf_binaries[49756736]` (`0x2F73A40`, type `DYN`) |

The library is **complete, not a truncated carve**: its own ELF header puts the
section-header table at file offset 4572 with 18 sections (ending at `0x14AC`),
the bytes from `0x14AC` to the end are zero padding, and the **next** ELF in
the image starts exactly at `0x2F75240` — i.e. `libxrz.so` ends at `0x1800`.

> **A trap worth recording.** The other carved window, `carved/elf_53.so`, is
> the file at image `0x2F65A40` — 57 344 bytes, a **different** library of the
> same app suite, whose section headers are corrupt in the image. The 128 KiB
> window runs **past** that file and into `libxrz.so`, so its apparent
> `/dev/io_enc` at window offset `0xE720` and its "vcom" symbol names at
> `0xE3D6`/`0xE403` are **`libxrz.so`'s own bytes**, not the other library's.
> The real file at `0x2F65A40` contains neither `/dev/io_enc` nor any `vcom`
> symbol. ⇒ there is exactly **one** VCOM-carrying user-space library in the
> image, and it is the one above.

`.dynsym` exports two VCOM entry points — note the names are `_startvcom` /
`_stopvcom`, not `_start` / `_stop`:

```
10: 00000651   68 FUNC GLOBAL  7  Java_xrz_com_vcom_VcomtestActivity_startvcom
14: 00000695   68 FUNC GLOBAL  7  Java_xrz_com_vcom_VcomtestActivity_stopvcom
```

`.rodata` at file offset `0x720` holds `"/dev/io_enc"`, `"/dev/newton"`,
`"/mnt/storage/newFileDir"`. The two functions, disarmed:

```
startvcom (0x651)                      stopvcom (0x695)
  ldr  r0, [pc, #60]  -> "/dev/io_enc"   ldr  r0, [pc, #60]  -> "/dev/io_enc"
  movw r1, #2048      (O_RDWR)           movw r1, #2048      (O_RDWR)
  blx  open@plt                         blx  open@plt
  movs r1, #234      (**0xEA**)          movs r1, #234      (**0xEA**)
  movs r2, #2                            movs r2, #1
  blx  ioctl@plt                         blx  ioctl@plt
  (retry while errno == EINTR)           (retry while errno == EINTR)
```

⇒ the OEM's VCOM test is **`open("/dev/io_enc")` + `ioctl(fd, 0xEA, 1|2)`**:
a **two-state GPIO preset**. **No millivolt constant exists anywhere in the
library** — its whole `.text` is `0x158` bytes and holds five JNI entry points
and the PLT; the only numeric arguments are `2` and `1`. ⇒ the number is
**not** in the OEM's user space. `VERIFIED`.

The Java half is absent: the class name `VcomtestActivity` occurs **twice in
the whole 162 MB image**, both times inside `libxrz.so`'s own `.dynstr`
(`0x2F73E28`, `0x2F73E55`); **no DEX in the image refers to it**, so there is
no Java-side resource list to read. `REJECTED` as a source.

## 3. The five `vcom_voltalgeN` names are labels on three pins, and the state is binary — `VERIFIED`

`enc_app_ioctl` (VA `0xC0694120`, file `0x28C120`) is the `/dev/io_enc` handler;
it has **zero** `BL` callers and is reached through the fops pointer at
`0xC07FE268`. Its dispatch is on the command number in `r5`, with the
**argument in `r4`**:

```
c0694150  cmp  r5, #0xeb / beq 0xc0694324   ; 0xEB -> the mkdir path
c069415c  cmp  r5, #0x96 / beq 0xc0694188
c0694164  cmp  r5, #0xea / bne 0xc069434c   ; 0xEA -> the VCOM path
c069416c  b    0xc06941b0
```

⇒ **the VCOM command is `0xEA` (234)**, not `0xEB`; `0xEB` is the *mkdir*
path (`"shy 1225 encrypt is mkdir =%d"`, string VA `0xC088BC32`). The VCOM
path announces itself with
`"vcom 0219 encrypt is IOCTL_VCOM_VOLTAGE_STATE=%d"` (VA `0xC088BB66`),
printing `r4` — the argument — as the state. Then:

```
c06941d4  cmp  r4, #2 / bne 0xc06942a0      ; state 2 -> "high"
c06942a0  cmp  r4, #1 / bne 0xc0694364      ; state 1 -> "low"; anything else
c0694364  mvn  r0, #0                      ;   -> -EINVAL
```

The two branches differ only in **which GPIOs are driven**:

| | "high" (`arg == 2`, `0xC06941DC`) | "low" (`arg == 1`, `0xC06942A8`) |
|---|---|---|
| GPIO **217** (`mov r0,#0xd9`) | direction output, value **1** | `gpio_request(217, "vcom_voltalge1")`, not driven |
| GPIO **216** (`mov r0,#0xd8`) | not touched | direction output, value **0** |
| GPIO **209** (`mov r0,#0xd1`) | direction output, value **1** | `gpio_request(209, "vcom_voltalge2")`, value **0** |
| GPIO **1** | requested **three times** with `vcom_voltalge3/4/5`, value **1** | requested **three times** with `vcom_voltalge3/4/5`, value **0** |

So: the state is **binary** (1 = low, 2 = high), and the five `vcom_voltalgeN`
names are **GPIO *request* labels** spread over **three** pins — 217, 209 and
**1** — with `vcom_voltalge3`, `4` and `5` all naming **GPIO 1** in both
branches. They are **not** five voltages, **not** a table, and **not**
temperature-indexed. `VERIFIED`.

Two further details that the earlier note in this repository got wrong:

* **The names are not a table.** The literal pool is at `0xC0694390` and the
  five strings are **interleaved** with two timestamp formats:
  `0xC0694390` = `vcom_voltalge3`, `0x394` = `vcom_voltalge4`, `0x398` =
  `vcom_voltalge5`, `0x39C` = `"shy 1228 now_time %d"`, `0x3A0` = `"shy 1228
  stop now_time %d"`, `0x3A4` = `vcom_voltalge1`, `0x3A8` = `vcom_voltalge2`.
  There is no base-plus-index table and no state-indexed lookup.
* **`tps65185_vcom_set` is not called from the ioctl.** The ioctl's only
  calls are `printk`, the GPIO helpers, `do_gettimeofday` and
  `rk29_mux_api_set`; it never reaches the driver. ⇒ the OEM's VCOM ioctl is
  a **GPIO preset**, and the **voltage** comes solely over USB (§1).

For reference, GPIO 217 = `papyrus-pwr` and 209 = `papyrus-vcom-ctl`
(`research/hardware/GPIO-PINMAP.md`); 216 and 1 are not named in the
recovered pin map.

## 4. The containers, the board config and the parameter block carry no voltage — `VERIFIED` (absent)

* **The waveform container.** The board's own container and the RK2906 OEM
  packet name **different panels**
  (`V220_C200_60_WN8231_ED060SCET1_B` vs `V220_C105_60_WN5E21_ED060XC5_CTC`),
  and their headers differ at `0x00`–`0x02` (size), `0x15`/`0x16`/`0x19`
  (version string) and `0x32`/`0x34`/`0x3B`–`0x3D` (panel code) — but the
  bytes at **`0x50` (`0x1F`)** and **`0x54` (`0x02`)**, right after the
  32-byte panel-code field, are **byte-identical** in both. A per-panel
  voltage would have to differ; a constant does not. ⇒ the container carries
  no VCOM field. `VERIFIED` (`E-296`).
* **The board configuration blob.** Recovered in full with
  `tools/kernel-recover/recover_board_config.py`: 173 mux pins, 28 EBC pins,
  the I²C client table (`rtc_hym8563` `0x51`, `tps65185` `0x68`, `cytts_touch`
  `0x71`, `act8931` `0x5B`; `encrypt` at `0x3D` is not registered there), and
  the board-init GPIO requests (`0xCA` = `GPIO_WIFI_POWER`, `0x81` =
  `charge led`). **No VCOM field, no calibration blob, no voltage table.**
  `VERIFIED` (absent).
* **The parameter block** (`research/factory-firmware/extracted/parameter.txt`)
  has fourteen keys (`FIRMWARE_VER` … `CMDLINE`) and **no VCOM field**.
  `VERIFIED` (absent).
* **The panel-module SPI path.** `epd_lut_from_spi_init` (VA `0xC05A1050`)
  reads 18 bytes over SPI (`mov r2,#0x12` at `0xC05A107C`), checks the magic
  `rkf:`+`v` at `sp+8..sp+12` (`0xC05A10C8`–`0xC05A10F8`) and a header
  checksum over bytes 13/15/17 (`cmp r3,#0x65` at `0xC05A1124`, i.e.
  `100·b[13] + 10·b[15] + b[17] == 5429`, `E-191`), then reads a 4-byte size
  and allocates the payload — it reads the **waveform container**, not a
  voltage. And on this board it **never runs**: `get_lut_position()` (VA
  `0xC05A5500`) is `mov r0,#1; bx lr`, so `rk29_ebc_probe` (VA `0xC05A40DC`)
  branches to the NAND path and the SPI path is **dead code** (`E-190`).
  `REJECTED` as a source, on both counts.
* **The module's own flash — and here it is not merely unreachable, it is
  unconnected.** E Ink says the VCOM lives in the **panel module's own
  storage**, an SPI device on the FPC. E Ink's ED060 datasheet §5.1 gives
  this panel's connector (`AXT434124`, 34 pins) in full: `VNEG, VPOS,
  VNEG, VPOS, VDD, VSS, VDD, VSS, XCL, XLE, XOE, XSTL, D0…D7, VCOM, NC,
  VCOM, NC, VGG, MODE1, VEE, CKV, VEE, SPV, NC, BORDER, NC, NC` — **no SCL,
  no NCS, no SDI, no SDO**. ⇒ the module's storage is **not brought out** on
  this panel's FPC: there is no pin to read it through, so no driver on this
  board could reach it even if one existed. `REJECTED` **structurally**
  (`E-305`) — the factory's SPI path is dead code here because this panel
  has no module bus to talk to.

## 5. The host-side program is not in this tree — `VERIFIED` (absent)

The OEM's PC tool is what issues the `CDB[5] == 0xF3` command, and it is not
here. `research/factory-firmware/original/teXet FW updater.exe` (966 656 B)
contains **no** `SCSI`, `CDB`, `vcom` or `rk29` string in **either** ASCII or
UTF-16 — the only USB-related strings it carries are `Rockusb` (×3),
`Driver` (×5) and `usb` (×4): the `rockusb` driver tree and nothing that
speaks SCSI. A scan of the whole 162 MB factory image finds **34** `vcom`
occurrences (case-sensitive; 48 case-insensitively, of which 8 are
substrings of unrelated C++ symbol names), and **every one is accounted for**:
the kernel's own strings, the kernel's XOR-obfuscated string pool, and
`libxrz.so`. The one other opener of `/dev/io_enc` in the image (image offset
**`0x109DD78`**, inside the initramfs window `carved/ramdisk_1.cpio.gz` at
image `0xB3FE40`; the neighbouring strings are `Fatal error in png output`,
`*******open enc device error******`, `encypt_flag=%d`,
`*******mx508_enc error******`) is a reader/OCR library that opens the device
to read a **flag**, and it carries **no `vcom` string at all** — there is no
second VCOM client. `REJECTED` as a source.

## 6. E Ink's own model puts the value on the panel lot — `CORROBORATED`

`research/eink/EINK-PUBLIC-SPEC.md` §S1/S3: the VCOM lives in the **panel's
own flash** (an SPI EEPROM on the FPC), and the waveform file carries only a
**`VCOM_OFFSET`** to it — *"User should set the Vcom to VCOM stored in the
module flash plus the VCOM_OFFSET"* — the value being *"a property of the
individual panel lot"*. The ED060 family's own datasheet says the same in one
line: *"Vcom is recommended to be set in the range of the assigned value
± 0.1 V"*. The word is **assigned**: it is assigned per lot and published
nowhere. ⇒ **the authoritative number is a property of this board's panel,
and it is on the panel module, not on the board.** `CORROBORATED` (E Ink's own
documents, via a public copy) — and unreachable to us, because the factory
software never reads that flash either (§4).

## 7. What is left: two hardware places, and one published band — `BLOCKED_HARDWARE`

| Where | What it would give | Status |
|---|---|---|
| **The TPS65185's held VCOM registers** (`0x03`/`0x04`, over I²C bus 1 at `0x68`) | the last voltage **this unit was told** to use — what the chip was *told*, not what it puts out | `BLOCKED_HARDWARE`; the read is already implemented (`firmware/kernel/src/vcom_hw.rs` prints `chip held code=… (… mV) before this kernel wrote anything`) and `INFERRED` as the factory's value, since a code may be a leftover of an earlier run |
| **The panel module's own flash** (`VCOM` + `VCOM_OFFSET`, §6) | the **lot's** VCOM — the value the panel actually wants | `REJECTED` **structurally** (`E-305`): this panel's connector has **no SPI pins**, so the module's storage is not brought out and no program on this board could read it — the factory's own SPI path is dead here for the same structural reason (§4) |
| **The rail itself, with a meter** | the truth | `BLOCKED_HARDWARE` — `H-014`; this is exactly what the `vcom-probe` variant exists for (`research/eink/VCOM-MEASURED-VOLTAGE.md`) |

**⇒ and the third constraint is a band, not a place (`E-304`).** The
panel's own datasheet bounds the number: **−2.5 … −0.3 V**, i.e. a magnitude
of **300 … 2500 mV**. Neither of the two places above stays inside that band
on its own — the chip's registers hold whatever the unit was *told* (a
leftover of an earlier run of this project's own image is as possible as the
factory's value), and the **meter reads the chip's output**, which the chip
can push up to **5.11 V**. ⇒ a number must be *measured* (or read from the
lot) **and** *in band* before it may drive the glass, and a **panel-driving**
build now refuses one that is not (`firmware/kernel/src/vcom_hw.rs`,
`scripts/build-board-image.sh`).

The **meter** remains the arbiter: a chip register says what the unit was
*programmed*, and only the rail says what is *there*. The **datasheet** asks
a third question — what the *glass* may take — and the rail alone cannot
answer it.

## 8. Corrections to earlier statements in this repository

1. **`research/unknown-aspects-wave2/VCOM-VOLTAGE-AND-I2C-CLOCK.md` claim 13
   is `REJECTED`.** It says the OEM JNI library's *"code is not in the
   repository: the carve windows hold its ELF header, its exported symbol
   names, its device-path string and its relocation tables — and no executable
   body"*, on the reasoning that the 128 KiB carve windows *"overlap; the
   library they belong to is larger than a window"*. The library is **6144
   bytes**, entirely inside `carved/elf_54.so` bytes `0x0000`–`0x17FF`, and
   its `.text` (`0x5C8`, `0x158` bytes) **is** executable code. The
   conclusion of that note (§4.4 — *"the two `u16`s the library hands to the
   ioctl are then plain constants at the `ioctl` call site"*) is **now
   executed, and it disproves the hope**: the ioctl arguments are `2` and `1`,
   not millivolts. The note's *method* was right; its *premise* was wrong.
2. **`E-171`'s "five VCOM levels" is `REJECTED` in its wording.** The five
   names are GPIO request labels on **three** pins (217, 209, **1**), and the
   ioctl state is **binary** (§3). `E-264` already softened this to "GPIO
   request names on pins 217/209"; the pin **1** and the binary state are
   new here.
3. **`E-264`'s parenthetical** — *"(This supersedes … §4.4, which planned to
   pull a library and read the value from the call site: no such library
   carries it.)"* — asserted, without the library in hand, that no library
   carries the value. **That assertion is now `VERIFIED`** (§2): the library
   is in the image and it carries no value. `E-264`'s conclusion stands; its
   supporting reason has been upgraded from assumption to fact.
4. **The ioctl number is `0xEA` (234), not `0xEB` (235)** — `0xEB` is the
   mkdir path (§3). The OEM library calls `0xEA`, which agrees.
5. `research/unknown-aspects-wave2/VCOM-VOLTAGE-AND-I2C-CLOCK.md` claim 12
   names the JNI entry points `..._start` / `..._stop`; the exported names are
   **`..._startvcom`** / **`..._stopvcom`** (§2).
6. **The project's own 4700 mV candidate was wrong** — the candidate is
   **1500 mV** now (`E-304`). 4700 mV lies **outside** the panel's published
   band (§7: **−2.5 … −0.3 V**, i.e. a magnitude of **300 … 2500 mV**), and
   the rail is **negative**: the chip would have put **−4.70 V** on the
   glass's common back-plane. It was never caught because the chip's own
   amplifier spans **0 … 5.11 V** — the chip's range is **wider** than the
   panel's, so "the chip can hold it" looked like "the glass may take it".

## 9. What to do next

Nothing offline will move this forward — the search is closed. The next step
is the **probe image**: bring the rail up, program the code, **read the chip
back** and hold the rail for the owner's meter (`H-014`,
`research/eink/VCOM-MEASURED-VOLTAGE.md`). The probe now **keeps** the code
the chip already holds when that code lies inside the panel's band
(300 … 2500 mV) — it is then the voltage this unit was last told to use, the
factory's own — and programs the project's candidate only when the chip holds
nothing, or something the panel could not take. A panel-driving image may
only be built with a **measured** voltage, and that measurement is a
**build-time input** (`TEXET_VCOM_MV` / `TEXET_VCOM_MEASURED`) — and it must
also lie inside the panel's own band, which the build now refuses otherwise
(`E-304`).
