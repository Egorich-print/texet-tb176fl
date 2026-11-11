# The VCOM voltage, and the clock gate that opens `i2c-1`
# teXet TB-176FL — wave 2

Status: **research-grade, evidence-backed**. Nothing was flashed, no device
was touched, no firmware source was modified.

Confidence labels follow `research/EVIDENCE-INDEX.md`: `VERIFIED` for bytes
read directly out of the recovered factory kernel (or read live off the
running board), `CORROBORATED` where an independent source confirms them,
`INFERRED` where the code implies but does not prove a value, `HYPOTHESIS`
where a reading is offered but not settled, and `UNKNOWN` where the fact
cannot be settled without the device, its schematic, or a measurement.

Companion documents: `research/unknown-aspects-wave2/VCOM-RAIL.md` (the
rail's register-level behaviour), `research/unknown-aspects-wave2/VCOM-ORDER.md`
(the factory's power order and the voltage's first chase),
`research/unknown-aspects-wave2/I2C-CONTROLLER.md` (the controller),
`research/unknown-aspects-wave2/TPS65185-REGS.md` (the register residues),
`research/media/RK29-VPU-REVERSE.md` §g (the CRU gate formula),
`research/kernel/BOARD-CONFIG.md` (the board's own tables).

---

## 0. The two answers, in one line each

| | answer | label |
|---|---|---|
| **FACT 1** — the VCOM voltage in millivolts | **No artefact in this repository carries it.** The factory computes it in *user space* — the level is `-(A×10 + B×1000)` millivolts, assembled from the OEM driver's own state — and the five presets are GPIO request names. The only place it exists in the factory is a **user-space** library in the system partition that this repository has only partially carved. | `UNKNOWN` (the value) / `VERIFIED` (that no recovered artefact carries it) |
| **FACT 2** — the `i2c-1` clock gate | **CRU `CLKGATE2_CON`, offset `0x64`, bit 12** — physical address **`0x2000_0064`** for this no-MMU kernel. Enable = **clear** the bit (active low). The bus-clock divider is **not** in the CRU: it is the controller's own `0x28` bits 5:0, value **`0x21`** for the board's 400 kHz target. | `VERIFIED` |

---

## 1. Sources and how to read the offsets

The source is the recovered factory kernel
`research/device/rkflashtool/kernel-from-device.bin` (sha256 `8d4c01a8…`,
5 339 176 bytes — byte-identical to the `kernel_0.Image` the tools carve out
of `teXet_TB-176FL_firmware_v1.0.img`).

Every offset in this note is a **kernel-file offset**. The virtual address of
a function is `offset + 0xC0408000` (`research/kernel/BOARD-CONFIG.md` §1,
measured, not assumed).

The external cross-check is the **public RK2918 tree**, commit
`39c3d4980d3a7451d5d7e0d7f64feb03f5516d72`
(`https://github.com/DJNoXD/rockchip-kernel-rk2918`), which this repository
already cites and whose `cru.h` the repository's own tool
`tools/media/derive-clock-gates.py` fetches. `CORROBORATED` marks a value
that the tree confirms independently.

---

# FACT 1 — the VCOM voltage in millivolts

## 2. The claim table

| # | claim | evidence | label |
|---|---|---|---|
| 1 | the **only** writer of the VCOM registers is `tps65185_vcom_set(level)` | factory file `0x1A4424` | VERIFIED |
| 2 | it has exactly **one** caller, in the OEM's `encrypt` ioctl path | factory file `0x2798FC` | VERIFIED |
| 3 | the level is computed from **two 16-bit fields of the driver's own per-device state struct**, at offsets `+0xDA` and `+0xDC` | `ldrh sl, [r0]` / `ldrh r0, [sb]` at file `0x2798D8` / `0x2798DC`, with `r0 = r4 + 0xDA` (`add r0, r4, #0xda` at file `0x278DEC`, parked at `sp+0x1C` by `str r0, [sp, #0x1c]` at file `0x278E14`) and `sb = r4 + 0xDC` (`add sb, r4, #0xdc` at file `0x278DFC`) | VERIFIED |
| 4 | the **arithmetic**: `level = -(A × 10 + B × 1000)`, where `A` is the `u16` at `+0xDA` and `B` the `u16` at `+0xDC` | `mov r3, #0xa` (file `0x2798CC`) then `smulbb sl, sl, r3` (`0x2798E0`); `mov r3, #0x3e8` (`0x2798E4`) then `smulbb r3, r0, r3` (`0x2798E8`); `add sl, sl, r3` (`0x2798F0`); `rsb r0, sl, #0` (`0x2798F8`); `bl tps65185_vcom_set` (`0x2798FC`) | VERIFIED |
| 5 | the level is in **millivolts**, and the register code is that in units of 10 mV | `papyrus_set_vcom_voltage` (file `0x1A3C90`): `rsb r0, r1, #0` / `mov r1, #0xa` / `bl __divsi3` ⇒ code = `(-level)/10`; the code is 9 bits (codes 0–511 = 0–5.11 V, `CORROBORATED` from the TPS65185 datasheet) ⇒ the level is in millivolts | VERIFIED |
| 5b | ⇒ **the pair for 4.70 V is `A = 70`, `B = 4`** (level 4700 mV ⇒ code 470) | (4) + (5): `70×10 + 4×1000 = 4700` | VERIFIED (the arithmetic) |
| 6 | the five "presets" are **GPIO request names**, not millivolts | `vcom_voltalge1` … `vcom_voltalge5` at files `0x483C14`, `0x483C23`, `0x483BB6`, `0x483BC5`, `0x483BD4` | VERIFIED |
| 7 | the factory kernel contains **no VCOM voltage table** — the full ASCII scan of the 5 339 176-byte image yields only: `setVcomVoltage`, `papyrus-vcom-ctl`, `ebc_vcom`, `ebc_vcom_power_on/off`, `vcom1`, `vcom2`, `gpio0b5_ebcvcom_smcblsn0_name`, the ioctl printk `vcom 0219 encrypt is IOCTL_VCOM_VOLTAGE_STATE=%d`, and the five GPIO names | full-string scan of the kernel image | VERIFIED |
| 8 | the **parameter block** carries no VCOM field | `research/factory-firmware/extracted/parameter.txt` (17 lines, keys `FIRMWARE_VER`, `MACHINE_MODEL`, `MACHINE_ID`, `MANUFACTURER`, `MAGIC`, `ATAG`, `MACHINE`, `CHECK_MASK`, `KERNEL_IMG`, `WAV_ADDR`, `CMDLINE`) | VERIFIED |
| 9 | the **waveform artefacts** carry no identified VCOM field | `research/eink/artifacts/waveform-tb176fl-board.rkf` (`rkf:v1.0`, `'Einks'`, panel `V220_C200_60_WN8231_…`); `research/kernel/WAVEFORM-SOURCE.md` — the `rkf` header's layout beyond the size word, the `rkf:v` magic and the vendor tag is `UNKNOWN` | VERIFIED (absent) / UNKNOWN (the format) |
| 10 | the **Onyx EPD profile** the brief mentions does not exist in the vendor material | `research/eink/ALREADER-EINK-STACK.md` addendum (2026-11-09): `EINK_TEXET176` is `REJECTED` — the names are DEX debug-info *local variable names*, and the APK carries no native library and no LUT blob | VERIFIED |
| 11 | the one place a "VCOM" byte exists in the repository is in a **different** container format | `research/references/WAVETABLE-FORMAT.md` line 27: `0x19 vcom_shifted u8` — the E Ink WBF/WRF header of the fread-ink reference, whose **scale is not given** and which is not this board's `rkf` container | VERIFIED (the field) / not applicable |
| 12 | **the presets do exist in the factory — in user space.** The factory system partition carries an OEM JNI library exporting `Java_xrz_com_vcom_VcomtestActivity_start` / `_stop` that opens **`/dev/io_enc`** — the very node the kernel's `encrypt` driver serves | `research/factory-firmware/extracted/carved/elf_53.so` file `0xE3D6` / `0xE403` (symbol names), `0xE720` (`/dev/io_enc`); `carved/elf_54.so` file `0x3D6` / `0x403`, `0x720` (`/dev/io_enc`) | VERIFIED |
| 13 | but that library's **code is not in the repository**: the carve windows hold its ELF header, its exported symbol names, its device-path string and its relocation tables — and no executable body | the ARM/Thumb scans of both 128 KiB windows find no code (every `svc 0` byte-pattern hit in them is inside a relocation/symbol table) | VERIFIED |
| 14 | ⇒ **the VCOM voltage the factory uses for a full refresh** | — | **UNKNOWN** |

## 3. The reasoning

The chain is short and it ends in user space:

```
user space  ──ioctl IOCTL_VCOM_VOLTAGE_STATE on /dev/io_enc──▶  kernel
   (the volts and the sub-volt part)                              encrypt driver
                                                                  │
                                                                  ▼
                                    level = -(A*10 + B*1000)  mV   (A = state+0xDA,
                                                                  │    B = state+0xDC)
                                                                  ▼
                                          papyrus_set_vcom_voltage(level)
                                                                  │
                                                                  ▼
                                          code = (-level)/10  →  VCOM1 = code & 0xFF
                                                                 VCOM2 = (code >> 8) & 1
```

`VCOM-ORDER.md` §5 already walked this chain to its end and concluded
`UNKNOWN`. What this note adds:

* **the arithmetic of the ioctl's argument** (claims 3–5b) — the level is
  `-(A × 10 + B × 1000)` **millivolts**, where `A` and `B` are two 16-bit
  fields of the OEM driver's own per-device state struct, and the register
  code is `(-level)/10`. The practical consequence is a **checkable
  identity**: to drive 4.70 V the driver must be holding `A = 70`, `B = 4`
  (4700 mV ⇒ code 470 ⇒ VCOM1 `0xD6`, VCOM2 `0x01`). `VCOM-RAIL.md` §5.5
  left the argument's layout `UNKNOWN`; the *arithmetic* is now settled.
  What is **not** settled is where in the **user's** ioctl argument those
  two fields come from — the copy into the state struct happens in the
  driver's ioctl entry, which is a different function and was not chased
  here.
* **the absence is now a whole-image fact**, not an inference from a couple
  of files (claim 7): every VCOM-bearing string in the factory kernel has
  been enumerated, and none of them is a voltage.
* **a named lead that did not previously exist** (claims 12–13): the
  factory's own VCOM test activity is present in the system partition and
  speaks to `/dev/io_enc`. The values are therefore *in the factory*, one
  layer above the kernel — they were never in the kernel image, which is why
  every kernel-side chase ended at `UNKNOWN`.

## 4. What would have to be measured, and on which pin

### 4.1 The measurement

**One scope capture of the panel's VCOM net while the factory's user space
walks the five presets.**

* Instrument: a **DC-coupled oscilloscope**, ≥ 10× probe, the probe's ground
  to the board's ground. The VCOM net is a DC level — the capture is five
  plateaus, not a waveform.
* What is driven: the OEM's `IOCTL_VCOM_VOLTAGE_STATE` ioctl on
  **`/dev/io_enc`**, once per preset, with the TPS65185's VCOM amplifier
  enabled (`ENABLE` register `0x01` bit per the factory's `0xAF`/`0x4F`
  sequence, `VCOM-RAIL.md` §5.2–§5.3).
* What comes out: **five plateau levels** — those are the five preset
  voltages. The preset that is in force **during a full (non-partial)
  update** is the one the project needs; the plateau in force at the moment
  the panel starts a GC16 full refresh is the answer.
* Cheap alternative that needs no user-space driver: read the **VCOM1
  (`0x03`) and VCOM2 (`0x04`) registers back over I²C** after each preset
  and convert with the factory's own arithmetic (code = `VCOM1 | (VCOM2 & 1)
  << 8`, millivolts = code × 10). That gives the *code* but not the
  *voltage*, because the code→voltage scale is datasheet-side — so it is
  the **scope** that settles it, and the register read only confirms the
  code.

### 4.2 Which pin

The VCOM net runs from the **TPS65185** (the OEM's "papyrus" E-Ink PMIC, I²C
address `0x68` on `i2c-1`) to the **E-Ink panel's flex connector**.

* The **connector pin number is `UNKNOWN`** — this repository has no
  schematic for the TB-176FL (`research/hardware/POWER-TREE.md` §"panel HV,
  VCOM" is `UNKNOWN` without a datasheet/hardware; `research/hardware/`
  carries no EPD flex pinout).
* The **scope point that is knowable without a schematic** is the
  **TPS65185's own VCOM output pin** — the IC is the only endpoint of that
  net that is on the board and identifiable. Probe there, not at the
  connector: it is the same net, and it is the point the chip can actually
  be checked at.
* **Do not** probe the panel's `VGH` / `VGL` / `VNEG` outputs — those are
  the high-voltage rails, they are not what is being measured, and a scope
  probe on them is how people destroy panels. The VCOM output of this part
  is the low-voltage, programmable one.

### 4.3 The safe default meanwhile

The project already carries a default and already labels it honestly:
`firmware/kernel/src/vcom_hw.rs`'s `VCOM_MV_DEFAULT = 4700` mV (code 470,
VCOM1 `0xD6`, VCOM2 `0x01`), described in that file as an *"UNCONFIRMED
DEFAULT — this is not a factory-verified value"*.

The **safe interim rule** is:

1. **Do not present 4700 mV as a factory value.** It is a *candidate*.
   `VCOM-ORDER.md` §5.1 and `vcom_hw.rs` already say this; this note
   confirms it against the whole image (claim 7).
2. **Program the VCOM code only when a refresh is actually about to
   happen**, and leave the amplifier alone otherwise. The panel's VCOM pin
   then never carries a voltage that has not been justified. (This is a
   sequencing change, not a constant change — the register write already
   exists in the driver and is already placed between the rail's power-up
   and the panel's power lines, `VCOM-ORDER.md` §3.)
3. **If the panel must be driven before the voltage is measured, drive it at
   4700 mV with the scope on the pin, and confirm the plateau before a long
   refresh.** The failure mode of *over*-driving a panel's VCOM is damage;
   the failure mode of *under*-driving is a washed-out image. A capture
   first is the only way to know which side of the window the candidate is
   on.
4. **Never drive VCOM with the panel unpowered and then power it**, and
   never with the rail up and the panel's VCOM amplifier left at a stale
   code: the factory's own order (rail **first** in both directions) is the
   reference (`VCOM-ORDER.md` §2), and it is the order the kernel already
   follows (`vcom_hw.rs`).

### 4.4 The cheapest way to obtain it *without* a scope

> ⚠ **SUPERSEDED 2026-11-10 (`E-264`).** The plan below — pull the library,
> read the `(A, B)` pair at the ioctl call site — **cannot work**, and the
> reason is now known: **the value is not on the device at all.** The factory
> kernel holds no constant and no device-side driver carries it; the
> millivolts arrive **from the USB host** in a vendor SCSI CDB
> (`CDB[5] = 0xF3`, `A` = u16 LE at `CDB[6..7]`, `B` = u16 LE at `CDB[8..9]`,
> `mV = −(A×10 + B×1000)`), handled at kernel file `0x2798A0`–`0x2798FC` — the
> **only** call site of `tps65185_vcom_set` in the image. The exhaustive
> negative covers the full 162 MB factory image, the complete 145 MB `system`
> ext3, all 123 system `.so`, all DEX and all 27 APKs: no VCOM value anywhere.
> The five `vcom_voltalge1..5` strings are **GPIO request names** on pins
> 217/209, not millivolts. ⇒ **a measurement on the rail is the only way** —
> the `vcom-probe` mode (`E-261`) exists for exactly this, and the OEM's
> PC-side tool is the only other holder of the number.
>
> The text below is kept as the record of what was planned and why it was
> tried.

If a scope is not available, the values can be read out of the factory's own
user space:

* **Pull the library.** `research/factory-firmware/extracted/carved/elf_53.so`
  and `elf_54.so` are 128 KiB *windows*, and they overlap; the library they
  belong to is larger than a window, which is why its code is missing. Pull
  the whole file — from the **running board** (`/system/lib/libvcom.so`, or
  whatever the carrier of `Java_xrz_com_vcom_VcomtestActivity_start` is
  named) or from the factory update image's `system` partition with a
  proper extractor rather than the carve windows. The two `u16`s the library
  hands to the ioctl are then plain constants at the `ioctl` call site.
* **Or the APK/DEX.** The activity is `xrz.com.vcom.VcomtestActivity`; its
  Java side may carry the preset list as a resource (a `values/…xml` or an
  array in the DEX), which is even easier to read than the native code.
* **Either way** this is a *device-day* task, and it is the *same* task as
  the scope capture in §4.1 — it yields the values the factory uses, not
  the voltage the panel wants, so the scope remains the arbiter.
* When reading the library, the number to look for is the **`(A, B)` pair**
  of claim 4 — the two 16-bit fields whose value is `A×10 + B×1000`
  millivolts. For 4.70 V that pair is **`(70, 4)`**.

---

# FACT 2 — the `i2c-1` clock gate

## 5. The claim table

| # | claim | evidence | label |
|---|---|---|---|
| 1 | the factory's i2c probe **does** gate the bus clock: `clk_get("i2c")` then `clk_enable` | `clk_get` at factory file `0x287C28` (the name literal `"i2c"` at file `0x472A3E`); `clk_enable` at file `0x287C3C`; `clk_disable` at file `0x287D60` | VERIFIED |
| 2 | the CRU **gate formula** is `offset = (id >> 5) * 4 + 0x5C`, `bit = id & 0x1F` | the factory's `gate_mode`, file `0x34930`–`0x3498C`: `ldrb r3, [r0, #0x44]` (file `0x34930`), `asr r0, r3, #5` (`0x34940`), `and r3, r3, #0x1f` (`0x34944`), `lsl r0, r0, #2` (`0x34948`), `add r0, r0, #0x5c` (`0x3494C`) | VERIFIED |
| 3 | the CRU base the factory uses is the **virtual** `0xFED0_0000` | `sub r0, r0, #0x1300000` (`0x3495C`) ⇒ `0x5C - 0x1300000 = 0xFED0_005C` | VERIFIED |
| 4 | the **physical** CRU base for a no-MMU kernel is **`0x2000_0000`** | tree's `RK29_CRU_PHYS` (`research/rk29-reference/RK2918-PERIPHERAL-MAP.md` §1: `0x20000000`); `E-241` — the loader's own literal `0x20000000`, and the factory's `0xFED0_…` addresses are its *virtual* ones, so this kernel must use the physical | VERIFIED / CORROBORATED |
| 5 | the **clock id** of the bus that carries the TPS65185 is **76** | the factory's own clock-binding table: the row `rk29_i2c.1` (file `0x4E10C4`), connection name `"i2c"` (`0x4E10C8`), points at the clock object at `0xC08EB1D0` (file `0x4E10CC`); that object's name is `"i2c1"` (`0x4E31D8`) and its **id byte at `+0x44` is `0x4C` = 76** (file `0x4E31D0` + `0x44`) | VERIFIED |
| 6 | ⇒ **gate register = CRU + `0x64`, bit 12** | (2) with id 76: `76 >> 5 = 2` ⇒ `2*4 + 0x5C = 0x64`; `76 & 0x1F = 12` | VERIFIED |
| 7 | the tree's `cru.h` **names** that gate: id 76 = **`CLK_GATE_I2C1`** | the tree's clock-gate enum, decoded by the repository's own `tools/media/derive-clock-gates.py`: `I2C0` = 26 → `0x5C` bit 26; **`I2C1` = 76 → `0x64` bit 12**; `I2C2` = 77 → `0x64` bit 13; `I2C3` = 78 → `0x64` bit 14; and `GPIO1…GPIO6` = 70…75 → `0x64` bits 6…11 | CORROBORATED |
| 8 | the tree's `cru.h` **names the register**: `CRU_CLKGATE2_CON = 0x64` | tree `cru.h:294` (the tree's `CLKGATE0..3_CON` = `0x5C`, `0x60`, `0x64`, `0x68`) | CORROBORATED |
| 9 | the factory's own clock templates **agree with the tree name-for-name** — a check that would have caught any offset error | factory template ids: `i2c0` 26 (`0x4E3180`+`0x44`), `i2c1` 76 (`0x4E31D0`), `i2c2` 77 (`0x4E3220`), `i2c3` 78 (`0x4E3270`); `gpio0` 24 (`0x4E32C0`), `gpio1` 70, `gpio2` 71, `gpio3` 72, `gpio4` 73, `gpio5` 74, `gpio6` 75 (`0x4E3310`…`0x4E34A0`); `dma1` 10, `dma2` 37, `gic` 11, `intmem` 12, `rom` 14, `ddr_phy` 18 — against the tree's `I2C0..3`, `GPIO1..6`, `WDT`, `SARADC`, `PWM`, `UART1..3`, `TIMER1..3` | VERIFIED (factory) / CORROBORATED (tree) |
| 10 | ⇒ **physical address `0x2000_0064`, bit 12** | (4) + (6) | VERIFIED |
| 11 | the gate is **active low**: *enabling clears the bit*, disabling sets it | `gate_mode`: `cmp r1, #0` / `bicne r3, ip, r1, lsl r3` (file `0x34974`) / `orreq r3, ip, r1, lsl r3` (file `0x34978`) — the same polarity `E-241` already records for `hclk_ebook` | VERIFIED |
| 12 | the factory masks interrupts around the read-modify-write | `cpsid i` at file `0x34954`, `str r3, [r0]` at `0x3498C` | VERIFIED |
| 13 | **only `CLKGATE3_CON` (`0x68`) is mirrored** into a RAM shadow; `0x64` is **not** | `cmp r0, #0x68` / `ldreq ip, [pc, #0x48]` (file `0x34958`, `0x34960`) — the mirror path is taken only for offset `0x68`; the tree has the same single `extern volatile u32 cru_clkgate3_con_mirror;` | VERIFIED |
| 14 | the controller's **source clock** for `i2c-1` is `pclk_periph`, whose live rate is **36 MHz** | the binding row's clock object has parent `0xC08E9698` = the clock named `pclk_periph` (file `0x4E1698`); the live boot log prints `…/aclk_periph/hclk_periph/pclk_periph): …/144/72/36 MHz` (`research/boot/live/factory-boot-20261109.txt` line 31) | VERIFIED |
| 15 | a clock with **no recalc function inherits its parent's rate verbatim** | the factory's `__clk_recalc` (file `0x352D8`): `ldr r3, [r0, #0x2c]` / `cmp r3, #0` / `beq` → `ldr r3, [r0, #0xc]` / `ldrne r3, [r3, #0x20]` / `strne r3, [r0, #0x20]`. The `i2c*` templates have **no** recalc function (`+0x2C = 0`) | VERIFIED |
| 16 | the board asks this controller for **400 kHz** | the platform data of every controller carries `0x61A80` = 400 000 at offset `0x0C` — for `i2c-1` at file `0x4E5050` | VERIFIED |
| 17 | the **divider lives in the controller**, not the CRU: six bits of the controller's enable register `0x28` | `rk29_i2c_clockrate` (file `0x287284`): `bic r2, r2, #0x3f` (`0x28732C`), `orr r5, r5, r2` (`0x287330`), `orr r7, r5, r7, lsl #3` (`0x287334`), `str r7, [r3, #0x28]` (`0x287338`) | VERIFIED |
| 18 | the field's **layout**: the *shift exponent* goes in **bits 2:0**, the *count* in **bits 5:3** — i.e. the register value is `exp | (rem << 3)`, **not** `(exp << 3) | rem` | the tree's own source, `drivers/i2c/busses/i2c-rk29.c` (same driver lineage): `tmp &= ~0x3f; tmp |= exp; tmp |= rem<<I2CCDVR_EXP_BITS;` with `I2CCDVR_EXP_BITS = 3` and `I2CCDVR_REM_BITS = 3`; and the factory's `orr r5, r5, r2` / `orr r7, r5, r7, lsl #3` put the exponent in the low bits | VERIFIED |
| 19 | the **rate formula**: `SCL = source / (5 × (rem + 1) × 2^(exp + 1))` | the tree's comment `/* scl = pclk/(5 *(rem+1) * 2^(exp+1)) */` and `rk29_i2c_calcdivisor`; the factory's `mul r1, r1, r2` / `lsl r1, r1, r3` / `__udivsi3` (file `0x287314`–`0x28731C`) | VERIFIED |
| 20 | ⇒ for `i2c-1`: **exp = 1, rem = 4** ⇒ **the register field is `0x21`** and the SCL is **360 000 Hz** | the search: `rem = source / (5 × target × 2^(exp+1))`, first `exp` with `rem ≤ 7`; at 36 MHz: `exp=0` → `36e6/4e6 = 9` (too big), `exp=1` → `36e6/8e6 = 4` ✓; `SCL = 36e6/(5×5×4) = 360 000` | VERIFIED (arithmetic) |
| 21 | that divider is **robust** to the source rate: any source in **[32 MHz, 64 MHz)** yields `exp = 1, rem = 4` ⇒ `0x21` | `rem(exp=0) = source/4e6 ≥ 8` ⇔ `source ≥ 32 MHz`; `rem(exp=1) = source/8e6 < 8` ⇔ `source < 64 MHz` | VERIFIED |

## 6. The reasoning

### 6.1 From "the controller needs a clock" to "this bit"

The factory's i2c probe is the Rosetta stone: it takes the clock **by name**
and **enables** it, so the gate is not optional — without it the controller's
registers are unreachable.

```
rk29_i2c_probe (file 0x287B80)
  0x287C28   bl  clk_get          ; r1 = "i2c" (literal at file 0x472A3E)
  0x287C2C   cmn r0, #0x1000      ; error check
  0x287C30   str r0, [r4, #0x13c] ; keep the clock pointer
  0x287C3C   bl  clk_enable       ; ◀── the gate is opened here
  ...
  0x287D60   bl  clk_disable      ; and closed at the end of the probe
```

`clk_get(dev, id)` is the tree's API (`include/linux/clk.h`:
`struct clk *clk_get(struct device *dev, const char *id)` →
`clk_get_sys(dev_id, con_id)`), and the factory's `clk_get_sys`
(file `0x342F0`) matches **two** strings: the *device* id against the clock's
name, and the *connection* id against the clock's parent's name.

The factory's own **clock-binding table** is the list those two strings are
matched against. It sits at file `0x4E10AC`, stride `0x14`, and each row is
`{ device name, connection name, clock object }`:

| row (file) | device name | connection name | clock object | clock's name | clock's parent | clock id |
|---|---|---|---|---|---|---|
| `0x4E10B0` | `rk29_i2c.0` | `i2c` | `0xC08EB180` | `i2c0` | `pclk_cpu` | 26 |
| **`0x4E10C4`** | **`rk29_i2c.1`** | **`i2c`** | **`0xC08EB1D0`** | **`i2c1`** | **`pclk_periph`** | **76** |
| `0x4E10D8` | `rk29_i2c.2` | `i2c` | `0xC08EB220` | `i2c2` | `pclk_periph` | 77 |
| `0x4E10EC` | `rk29_i2c.3` | `i2c` | `0xC08EB270` | `i2c3` | `pclk_periph` | 78 |

The device names are the factory's own (`rk29_i2c rk29_i2c.1: i2c-1: RK29
I2C adapter.`, `research/boot/live/factory-boot-20261109.txt` line 71), so the
row for our bus is unambiguous: **`rk29_i2c.1` → the clock object named
`i2c1`**, whose id byte — the one `gate_mode` reads at `+0x44` — is **76**.

The clock objects are templates in the factory's data section
(`i2c0` at file `0x4E3180`, `i2c1` at `0x4E31D0`, `i2c2` at `0x4E3220`,
`i2c3` at `0x4E3270`; stride `0x50`), each with the gate function pointer
at `+0x28` = the factory's `gate_mode` (`0xC043C930`) and the id byte at
`+0x44`.

### 6.2 The independent check that the formula is being read correctly

The formula of claim 2 and the id of claim 5 are two separate readings. If
either were wrong, the answer would be wrong. Three independent things
confirm them:

1. **The tree's enum names the id.** `CLK_GATE_I2C1` is id **76** in the
   tree's `cru.h`, and the tree's `cru.h` names the register
   `CRU_CLKGATE2_CON = 0x64`. The factory's own clock templates carry the
   ids the tree's enum gives them *by name* — **twenty for twenty**:

   | factory template | id | the tree's name for that id | | factory template | id | the tree's name |
   |---|---|---|---|---|---|---|
   | `dma1` | 10 | `DMA1` | | `gpio0` | 24 | `GPIO0` |
   | `gic` | 11 | `GIC` | | `i2c0` | 26 | `I2C0` |
   | `intmem` | 12 | `INTMEM` | | `pclk_periph` | 34 | `PCLK_PEIRPH` |
   | `rom` | 14 | `ROM` | | `dma2` | 37 | `DMA2` |
   | `ddr_phy` | 18 | `DDR_PHY` | | `gpio1` | 70 | `GPIO1` |
   | | | | | `gpio2` | 71 | `GPIO2` |
   | | | | | `gpio3` | 72 | `GPIO3` |
   | | | | | `gpio4` | 73 | `GPIO4` |
   | | | | | `gpio5` | 74 | `GPIO5` |
   | | | | | `gpio6` | 75 | `GPIO6` |
   | | | | | **`i2c1`** | **76** | **`I2C1`** |
   | | | | | `i2c2` | 77 | `I2C2` |
   | | | | | `i2c3` | 78 | `I2C3` |

   (factory ids read at each template's `+0x44`; the tree's names decoded from
   its `cru.h` enum by the repository's own tool. `pclk_periph`'s id byte is
   `0x22` = 34 at file `0x4E1698` + `0x44` — the same register `0x60` bit 2.)
2. **The formula already in the repository produces a known-good answer.**
   `research/media/RK29-VPU-REVERSE.md` §g applies it to `HCLK_EBOOK`
   (id 102) and gets `0x68` bit 6 — which `E-241` independently verified on
   the real board, and which this kernel already writes
   (`crates/platform-rk29/src/bringup.rs`: `CRU_CLKGATE3_OFFSET = 0x68`, bit
   6, physical `0x2000_0068`). The same formula on id 76 must therefore
   give the right answer.
3. **The register name matches.** `0x64` is `CRU_CLKGATE2_CON` in the tree;
   `0x68` is `CRU_CLKGATE3_CON`, the one the factory mirrors. The factory's
   mirror test is `cmp r0, #0x68` — so `0x64` gets a plain read-modify-write.

### 6.3 The exact read-modify-write sequence

```c
/* Physical CRU base 0x2000_0000 (no MMU).
   Gate register = CRU + 0x64 (CRU_CLKGATE2_CON); bit 12 = CLK_GATE_I2C1.
   Polarity is ACTIVE LOW: a SET bit means the clock is GATED OFF.       */

#define I2C1_GATE_REG   0x2000_0064u
#define I2C1_GATE_BIT   12u

static void i2c1_clock_enable(void)
{
    uint32_t v;

    interrupts_disable();                    /* the factory does cpsid i here */
    v = *(volatile uint32_t *)I2C1_GATE_REG; /* read */
    v &= ~(1u << I2C1_GATE_BIT);            /* CLEAR the bit  -> open the gate */
    *(volatile uint32_t *)I2C1_GATE_REG = v;/* write back    */
    interrupts_enable();
}
```

Notes that are easy to get wrong:

* **Clear, do not set.** `E-241` records this polarity for `hclk_ebook` and
  the factory's `gate_mode` confirms it for every gate: *enabling* is the
  `bic` (file `0x34974`), *disabling* is the `orr` (file `0x34978`).
* **No mirror.** Only `CLKGATE3_CON` (`0x68`) is mirrored into the factory's
  RAM shadow; `0x64` is a plain RMW on the register itself.
* **One register, many bits.** `0x64` (`CLKGATE2_CON`) holds every gate the
  tree's enum puts at ids 64…95 — `UART1`…`SPI1`, `GPIO1`…`GPIO6`,
  **`I2C1`/`I2C2`/`I2C3`**, `WDT`, `SARADC`, `PWM`, and more. The I²C gates
  are: `I2C0` in `0x5C` bit 26, and **`I2C1`/`I2C2`/`I2C3` in `0x64` bits
  12/13/14**. Opening `i2c-1` must not disturb the other bits — hence the
  read-modify-write, and hence the reason to *not* write a literal.

### 6.4 The divider: yes, it is needed — and it is not in the CRU

The bus clock's **divider is the controller's own**: six bits of the
controller's enable register `0x28` (bits 5:0). The CRU contributes only the
gate.

The factory computes the field in `rk29_i2c_clockrate` (file `0x287284`):

```
target  = platform data 0x0C            ; 400 000 for every controller
5*target = 2 000 000
exp = 0, 1, 2, … :  rem = source / (5*target << (exp+1))
                   stop at the first exp with rem <= 7
                   (if none, clamp: exp = rem = 7)
achievable SCL = source / (5*(rem+1) << (exp+1))
write:  reg = (reg & ~0x3F) | exp | (rem << 3)
```

For `i2c-1`: source = 36 MHz, target = 400 kHz ⇒ **exp = 1, rem = 4** ⇒
**register `0x28` bits 5:0 = `0x21`**, and the SCL that comes out is
**360 000 Hz**.

**The order of the sequence** (from `rk29_i2c_init_hw`, file `0x2873AC`):

```
1. 0x28 |= 0x80                  ; reset            (file 0x2873C0)
2. udelay(1 000 000)             ;                  (file 0x2873B4, pool 0x10624C)
3. 0x28 &= ~0x80                 ; reset released   (file 0x2873D8)
4. rk29_i2c_clockrate(dev)       ; ◀── writes the divider into 0x28 (file 0x2873E0)
5. 0x14 = 0 ; 0x1C = 0 ; 0x1C = 0                  (files 0x2873F0, 0x2873F8, 0x287400)
6. 0x28 |= 0x40                  ; the controller runs (file 0x287410)
```

So the divider is written **after** the reset is released and **before** the
controller is enabled.

### 6.5 What the gate does *not* settle

Opening the gate is necessary but not sufficient: the **source** of
`pclk_periph` is selected in the CRU's `CLKSEL` block (`0x14`–`0x58`), and
this kernel runs **no clock-init** — the factory's `rk29_clock_init` is what
programs those selectors, and this kernel has no equivalent. The live boot
log's rate table (`pclk_periph` = 36 MHz) is what the **factory's** clock
init produced.

⇒ **UNKNOWN**: which `CLKSEL` field selects `pclk_periph`'s source, and what
value it must hold. It does not block the gate work — the divider of claim
20 is the same `0x21` for any source in 32–64 MHz (claim 21) — but it does
mean the **achieved** SCL rate is only 360 kHz *if* the peripheral bus clock
is already at 36 MHz when our kernel runs.

*Cheapest way to settle it:* disassemble the factory's `clksel_set_rate_shift`
(VA `0xC043C8C4`, file `0x348C4`) and `clksel_recalc_shift`
(VA `0xC043C82C`, file `0x3482C`), which are the functions the
`pclk_periph` template points at (`+0x2C` and `+0x30`, files `0x4E16C4` and
`0x4E16C8`), and read the `CLKSEL` index and value they use. That is the
same route that settled the gate id.

### ⚠ SUPERSEDED (2026-11-11, `E-322`) — the divider is **not** robust here

> The note above says the divider of claim 20 is the same `0x21` for any source
> in 32–64 MHz (claim 21), and that the achieved rate is 360 kHz *if* the
> peripheral bus clock is at 36 MHz. **The board has answered the second half:
> it is not.**
>
> The board's own timer 3 measures **74 856 240 Hz** in *our* tree — the
> tree the **loader** left — against the factory's nominal 36 MHz
> (`research/boot/live/probe-fail-clock-20261111.txt`, `research/boot/CLOCK.md`
> §3.5). That is **2.08×** the nominal, so the divider `0x21` means
> **748 562 Hz** on the wire, not 360 kHz — past the TPS65185's Fast mode
> (400 kHz) — and the failed probe's own report shows that divider in the
> controller's register (`vcom: en=0x61`).
>
> ⇒ the *robustness* of claim 21 was never the property that mattered: it
> holds only inside the 32–64 MHz window, and this board's tree is outside it.
> The driver now takes the **measured** rate as the source and asks for
> **100 kHz** — the divider's search then lands the bus in **[50 kHz,
> 118 kHz] for any source from 1 MHz to 1.2 GHz**, so the unknown factor
> between timer 3 and `pclk_periph` cannot break the bus.
>
> The *open* question above — which `CLKSEL` field selects `pclk_periph`'s
> source — is still open, and it no longer blocks anything: the bus no
> longer depends on knowing it.

---

## 7. Corrections this note forces on other documents

These are **not** edits — this note owns no file but itself. They are listed
so whoever owns each document can act.

| # | document | what it says | what the evidence says |
|---|---|---|---|
| 1 | `research/unknown-aspects-wave2/I2C-CONTROLLER.md` §6.1 | the `"i2c"` clock's parent is `pclk_cpu` (37 MHz) | true for **`i2c0`** only. The `i2c1` clock's parent is **`pclk_periph` = 36 MHz** (binding table row `0x4E10C4`; boot log line 31). The note read the `i2c0` template (`0x4E3180`) and generalised it. |
| 2 | `research/unknown-aspects-wave2/I2C-CONTROLLER.md` §6 | the divider is `(hi << 3) | lo`, and 400 kHz ⇒ `0x0C` | the register layout is **`exp | (rem << 3)`** — the exponent in bits 2:0, the count in bits 5:3 (the tree's `i2c-rk29.c`). The 400 kHz value is therefore **`0x21`**, not `0x0C`. The *pair* (exp 1, rem 4) was right; the *encoding* was inverted. |
| 3 | `crates/platform-rk29/src/i2c.rs` `clock_divider` / `scl_hz` | encode and decode `(hi << 3) | lo` | the two are self-consistent but **both** are the wrong way round for the hardware. On the real chip, `0x0C` decodes as exp 4 / rem 1 ⇒ SCL = source/320 = **112.5 kHz** at 36 MHz, not 370 kHz. The correct field is `0x21`. |
| 4 | `firmware/kernel/src/vcom_hw.rs` `I2C_SOURCE_HZ_DEFAULT` | 37 MHz, "the `"i2c"` clock's parent is `pclk_cpu`" | for **`i2c-1`** the parent is `pclk_periph` = **36 MHz**. The divider field is unchanged (`0x21` either way), but the achieved rate is 360 kHz, and the *reason* given for the constant is wrong. |
| 5 | `research/unknown-aspects-wave2/VCOM-ORDER.md` §6 item 5 | "the controller's `"i2c"` clock — its rate and the gate that opens it" | the **gate** is now settled (CRU `0x64` bit 12). The **rate** is 36 MHz for `i2c-1`, from `pclk_periph`. |
| 6 | `research/unknown-aspects-wave2/VCOM-RAIL.md` §5.5 / `VCOM-ORDER.md` §5 — "the *naming* of the two `u16` fields in the ioctl argument is `UNKNOWN`" | the **arithmetic** is settled: `level(mV) = A×10 + B×1000` with `A` at the state struct's `+0xDA` and `B` at `+0xDC`; hence 4.70 V ⇒ `A = 70`, `B = 4`. The **user-side** argument layout is still `UNKNOWN`. |
| 7 | `research/EVIDENCE-INDEX.md` `E-252` | "IRQ 74" for `i2c-1` | `I2C-CONTROLLER.md` §2.2 already corrected this (74 is `i2c-2`'s); `i2c-1`'s IRQ is **73**. `E-252` still carries the old number. |
| 8 | `firmware/kernel/src/vcom_hw.rs` (module header) | "the CRU register that opens `i2c-1`'s clock is **not known** — ADR-0009 forbids an unconfirmed MMIO write" | it is now known and **verified** (claims 5–10, cross-checked against the tree's enum and against `hclk_ebook`'s already-working gate). The fail-closed behaviour may stay until the code is changed, but the *reason* no longer holds. |

## 8. What stays unknown

| # | unknown | the single step that settles it |
|---|---|---|
| 1 | **the VCOM voltage the factory uses for a full refresh** | one scope capture of the VCOM net (the TPS65185's VCOM output pin) while the factory's user space walks the five presets through `IOCTL_VCOM_VOLTAGE_STATE` on `/dev/io_enc` — §4.1 |
| 2 | the five presets' millivolts as *numbers* (as opposed to the measured voltage) | pull the OEM's `xrz.com.vcom.VcomtestActivity` library whole (not a 128 KiB window) from the running board or the factory image's `system` partition — §4.4 |
| 3 | the connector pin number of the VCOM net | a schematic of the TB-176FL's EPD flex (the chip-side pin is identifiable without one) |
| 4 | the CRU `CLKSEL` field that selects `pclk_periph`'s source, and the value | disassemble the factory's `clksel_set_rate_shift` (VA `0xC043C8C4`) / `clksel_recalc_shift` (VA `0xC043C82C`) — §6.5 |
| 5 | whether our kernel's boot leaves `pclk_periph` at 36 MHz (i.e. whether the ROM/loader pre-programs the `CLKSEL` block) | read CRU `0x14`–`0x58` once on the board, or read it out of the loader's own clock init |
| 6 | the meaning of the `vcom_shifted` byte in the E Ink WBF/WRF header (`research/references/WAVETABLE-FORMAT.md` line 27) — and whether this board's `rkf` container has an analogous field | the E Ink waveform specification; the `rkf` container's header layout |

---

## 9. Reproducing this

```bash
# the kernel, the symbol table and the disassembler the notes use
python3 tools/kernel-recover/recover_factory_kernel.py \
    research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img /tmp/texet-work
python3 tools/kernel-recover/disasm.py c068fb80 0x300   # rk29_i2c_probe: clk_get/clk_enable
python3 tools/kernel-recover/disasm.py c043c930 0x60    # gate_mode: the id -> register/bit formula
python3 tools/kernel-recover/disasm.py c043d620 0x90    # clk_enable_nolock: the gate call
python3 tools/kernel-recover/disasm.py c043d2d8 0x80    # __clk_recalc: a clock without a recalc fn
python3 tools/kernel-recover/disasm.py c068f284 0x128   # rk29_i2c_clockrate: the divider
python3 tools/kernel-recover/disasm.py c068f3ac 0x80    # rk29_i2c_init_hw: the order
python3 tools/kernel-recover/disasm.py c06818d8 0x60    # the ioctl's level arithmetic
python3 tools/kernel-recover/disasm.py c043c2f0 0xd0    # clk_get_sys: the two-string match

# the tree's clock-gate enum (the repository's own tool)
tools/media/derive-clock-gates.py /tmp/vpu

# the binding table, the clock templates and the id bytes
python3 - <<'PY'
import struct
d = open('/tmp/texet-work/kernel_0.Image','rb').read()
for n in range(4):                       # the four rk29_i2c rows
    off = 0x4E10B0 + n*0x14
    dev, con, clk = struct.unpack_from('<3I', d, off)
    gid = struct.unpack_from('<I', d, clk-0xC0408000+0x44)[0] & 0xff
    print(hex(off), hex(dev), hex(con), hex(clk), 'id', gid,
          '-> offset', hex((gid>>5)*4+0x5c), 'bit', gid & 0x1f)
PY
```

Cross-refs: `E-047`, `E-112`, `E-125`, `E-169`, `E-171`, `E-174`, `E-181`,
`E-184`, `E-239`, `E-240`, `E-241`, `E-252`, `Q-003`, `Q-007`, `C-6`, `C-7`,
`C-21`.

---

## 10. As implemented

**2026-11-10.** The two facts above are now in the code, and the code is
what the host tests check.

| what | where | the value |
|---|---|---|
| the gate write | `firmware/kernel/src/vcom_hw.rs` — `open_i2c1_clock_gate()` | CRU + `0x64`, bit 12 **cleared**, read-modify-write, IRQ masked |
| the gate's register and bit | `crates/platform-rk29/src/i2c.rs` — `CRU_CLKGATE2_OFFSET`, `I2C1_CLOCK_GATE_BIT` | `0x64`, `1 << 12` |
| the divider | `crates/platform-rk29/src/i2c.rs` — `clock_divider()` / `scl_hz()` | `exp \| (rem << 3)` ⇒ `0x21` for 400 kHz from 36 MHz ⇒ **360 kHz** |
| the source clock | `crates/platform-rk29/src/i2c.rs` — `I2C1_SOURCE_HZ`; `firmware/kernel/src/vcom_hw.rs` — `I2C_SOURCE_HZ_DEFAULT` | **36 MHz** (`pclk_periph`) |

The gate write is a **read-modify-write of the CRU's `CLKGATE2_CON`** with
the IRQ masked around it, the way the factory's `gate_mode` does it
(`cpsid i` at file `0x34954`, the `bic` at `0x34974`, the store at
`0x3498C`):

```rust
mask_interrupts();
let value = bus.read32(bringup::Block::Cru, i2c::CRU_CLKGATE2_OFFSET);
bus.write32(
    bringup::Block::Cru,
    i2c::CRU_CLKGATE2_OFFSET,
    value & !i2c::I2C1_CLOCK_GATE_BIT,
);
```

The **board** build (`panel-hw`) opens that gate; a build with **no CRU to
write** (the host, the QEMU model) still **fails closed** with
`VcomHwError::I2cClockNotRunning`. The host tests check both: the gate
write against a **fake CRU**, and the fail-closed host path
(`firmware/kernel/tests/vcom_hw.rs`).

The **voltage** has not moved: `VCOM_MV_DEFAULT = 4700` is still an
**unconfirmed default**, and the VCOM code is still programmed only when a
refresh is about to happen.

§8 item 4 (which `CLKSEL` field selects `pclk_periph`'s source) and item 5
(whether our kernel's boot leaves it at 36 MHz) are still open: the
**divider** is `0x21` for any source in 32–64 MHz (claim 21), but the
**achieved** 360 kHz is conditional on `pclk_periph` really being at 36 MHz
when this kernel runs — this kernel does no clock init.

---

## 11. As implemented — the VCOM **probe** (`vcom-probe`)

**2026-11-10.** The voltage is still `UNKNOWN`, so the next image brings the
**rail** up **without driving the panel**: the rail is measured on the pad
while it is live, and the glass is not excited at all.

The mode is the kernel's `vcom-probe` feature (`firmware/kernel/Cargo.toml`),
**off by default** like `panel-hw`. With it on, the board's drive path
(`firmware/kernel/src/vcom_hw.rs`'s `drive_with_rail`) runs
[`vcom_probe()`] instead of the panel drive:

| # | step | the factory's own |
|---|---|---|
| 1 | the **`i2c-1` clock gate** — CRU `0x2000_0064`, bit 12 cleared, then read back | `gate_mode`, file `0x34930` |
| 2 | the **rail up** — the chip's probe, then `ENABLE 0x20` → `ENABLE 0xAF` | `papyrus_hw_power_req`, file `0x1A4570` |
| 3 | the **VCOM code** — the unconfirmed 4700 mV default (code 470) | `tps65185_vcom_set`, file `0x1A4424` |
| 4 | the **read-back** — the chip's own VCOM1 and VCOM2, over the same bus | files `0x1A4494` / `0x1A44A8` |
| 5 | the **measurement window** — the rail held up, with a countdown | — (this project's own) |
| 6 | the **rail down** — `ENABLE 0x6F`, the settle, `ENABLE 0x4F` | file `0x1A4608` / `0x1A463C` |

The console carries the whole story:

```
vcom-probe: rail up (ENABLE 0x20 → 0xAF)
vcom-probe: chip id=0x1A
vcom-probe: chip echoed vcom1=0xD6 vcom2=0x41 → code=470
vcom-probe: code=470 (4700 mV, UNCONFIRMED) — rail up, measure now
vcom-probe: holding the rail up ~30 s (a calibrated spin: the window is approximate — INFERRED)
vcom-probe: ... ~30 s left
vcom-probe: ... ~25 s left
vcom-probe: ... ~20 s left
vcom-probe: ... ~15 s left
vcom-probe: ... ~10 s left
vcom-probe: ... ~5 s left
vcom-probe: rail down
```

**The window is approximate, and says so.** The kernel has **no tick source**
(`Milestone::TimerReady` is still *pending*), so the hold is the same
**calibrated spin** the rail's own delays use: the *nominal* duration is 30 s
in five-second steps, but the real one is only **around** it — this SoC's
clock was never measured and the spin's own calibration is a worked estimate
(`INFERRED`). The window is therefore "roughly 10–40 s", not exactly 30.

**Failing closed.** If the rail does not come up, if the chip does not
acknowledge, or if the read-back fails, the probe prints the error, **brings
the rail back down** and reports it — and the panel is never touched, because
the probe does not know the panel exists. A code the chip does **not** hold
is not a failure but a loud warning: the measurement is still worth taking,
and the printed line says which code the chip really holds.

The **full panel path** — rail → VCOM → panel → frame → rail down — stays
available and unchanged for when the voltage has been measured.
