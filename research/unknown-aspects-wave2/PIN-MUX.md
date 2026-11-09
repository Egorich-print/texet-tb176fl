# The pin mux: are the panel's GPIOs muxed as GPIO after a reset?

**Question.** Our kernel boots from the loader and never runs the factory's
board init, yet it drives GPIO pins directly. The factory kernel configures
the pin **mux** (the GRF's `GPIOxL_CON` / `GPIOxH_CON` iomux registers).
`crates/platform-rk29/src/bringup.rs` writes only the GPIO data register
(`+0x00`) and direction register (`+0x04`) — never an iomux register.
**Are these pins muxed as GPIO after a reset on this board, or must our
kernel write the GRF iomux registers itself before it may drive them?**

**Method.** Static analysis of the recovered factory kernel
`research/device/rkflashtool/kernel-from-device.bin` (sha256 `8d4c01a8…74b5c`,
5 339 176 bytes; VA base `0xC0408000`, so `VA = file offset + 0xC0408000`),
its symbol table, and — as a cross-check — the public Rockchip RK2918
Linux 3.0.8 tree (`arch/arm/mach-rk29/`, commit `39c3d498…`). No device was
touched, nothing was flashed, no factory file was modified.

**Status.** The layout is **VERIFIED** from the factory's own binary *and*
from the public tree, which agree entry for entry. The **reset default is
GPIO**, so **our kernel must not write the mux** — see §5. Two residuals
stay **UNKNOWN** (§7); each has one measurement that would settle it.

Companion documents: `research/EVIDENCE-INDEX.md` (`E-247` — the power key
is GPIO 199; `E-250` — the loader's recovery key is `GPIO4_A0`),
`research/unknown-aspects-wave2/VCOM-RAIL.md` (the VCOM rail behind GPIO
217), `research/rk29-reference/RK2918-PERIPHERAL-MAP.md` §1e (the GRF's
physical base).

---

## 1. The GRF's iomux registers

The GRF (global register file) holds one **2-bit** function field per pad.
The factory kernel sees the GRF at `0xFED08000`; this firmware runs without
an MMU and uses the **physical** `0x2000_8000`
(`research/rk29-reference/RK2918-PERIPHERAL-MAP.md` §1e — `RK29_GRF_PHYS
0x20008000`, `rk29_iomap.h:123-125`; the factory's own iomap row reads
`0xFED08000` / `0x20008000`).

| thing | value | evidence | label |
|---|---|---|---|
| GRF base (physical) | `0x2000_8000` | the factory's iomap row; `rk29_iomap.h:123-125` | VERIFIED |
| first iomux register | `GRF + 0x48` (`GPIO0L_CON`) | the factory's mux table (first entry points at `0xFED08048`); `iomux.h:480` | VERIFIED |
| field width | **2 bits** | the factory's mux table: `interleave` = 2 in all 178 entries; `rk29_mux_set` masks with `mvn r1, ip, lsl r1` (= `~(-1 << width)`), file `0x34644` | VERIFIED |
| bit position | `2 * (pin mod 16)` | the factory's mux table: e.g. `GPIO5_D2` → shift 20 (`2 * (26 mod 16)`) | VERIFIED |
| **function 0** | **GPIO** | the factory's own call sites (§4) and the public tree's constants `GPIO5H_GPIO5D2 0`, `GPIO5H_PWM1 1`, `GPIO5H_UART1_SIR_IN 2` | VERIFIED |

The twelve registers — one pair per GPIO port:

| port | low half (`L`) | high half (`H`) |
|---|---|---|
| 0 | `GRF + 0x48` | `GRF + 0x4c` |
| 1 | `GRF + 0x50` | `GRF + 0x54` |
| 2 | `GRF + 0x58` | `GRF + 0x5c` |
| 3 | `GRF + 0x60` | `GRF + 0x64` |
| 4 | `GRF + 0x68` | `GRF + 0x6c` |
| 5 | `GRF + 0x70` | `GRF + 0x74` |
| **6** | **none** | **none** |

`VERIFIED` — the factory's mux table lists exactly these twelve registers;
the public tree's `iomux.h:480-491` lists the same twelve as
`RK29_IOMUX_GPIO0L_CON` … `RK29_IOMUX_GPIO5H_CON`, and no GPIO6 pair.

### 1.1 The coverage is uneven — and that matters

The factory's mux table holds exactly **178** entries. The public tree's
table holds the same 178, with the same registers, the same shifts and the
same names (compared entry by entry). The gaps are real:

| register | fields | pins with a field | pins **without** one |
|---|---|---|---|
| `GPIO0L` (`0x48`) | 11 | 5–15 | 0–4 (NAND flash data) |
| `GPIO0H` (`0x4c`) | 16 | 16–31 | — |
| `GPIO1L` (`0x50`) | 16 | 0–15 | — |
| `GPIO1H` (`0x54`) | 16 | 16–31 | — |
| `GPIO2L` (`0x58`) | 16 | 0–15 | — |
| `GPIO2H` (`0x5c`) | 16 | 16–31 | — |
| `GPIO3L` (`0x60`) | 16 | 0–15 | — |
| `GPIO3H` (`0x64`) | 16 | 16–31 | — |
| `GPIO4L` (`0x68`) | 11 | 5–15 | 0–4 (NAND flash data) |
| `GPIO4H` (`0x6c`) | 16 | 16–31 | — |
| `GPIO5L` (`0x70`) | 13 | 3–15 | 0–2 |
| `GPIO5H` (`0x74`) | 15 | 16–30 | 31 (`GPIO5_D7`) |
| **port 6** | — | — | **every pad** |

`VERIFIED` (the factory's table, plus the public tree's `iomux.c`
`MUX_CFG` lines and `iomux.h`'s per-pin constants).

Two consequences:

* **Every GPIO port-6 pad is a GPIO, full stop.** Port 6 has a *pull*
  register (`GRF_GPIO6_PULL 0x0090`) but no function register.
* **`GPIO4_A0` — the loader's recovery key — has no function field.** It
  falls in the `GPIO4L` gap, together with `GPIO4_A1`…`GPIO4_A4`, the NAND
  flash data pads. That is why the factory's mux *name* table has no
  `gpio4a0` entry (the previous agent's finding): **there is nothing to
  name, and nothing to mux.** The same holds for `GPIO4_A0` in the public
  tree — `iomux.h` defines `GPIO4L_GPIO4A5` … `GPIO4L_GPIO4A7` and
  `GPIO4L_GPIO4B0` … `GPIO4L_GPIO4B7`, and nothing for `A0`…`A4`.

---

## 2. The factory's mux table, as it lies in the binary

The table is a plain array of 28-byte records at **VA `0xC08E73D0` (file
`0x4DF3D0`)**, 178 records long. The record layout was recovered from the
factory's own code and then confirmed against the public tree's
`struct mux_config` (`iomux.h:714-722`):

| offset | field | factory's code | public tree |
|---|---|---|---|
| `+0x00` | `name` | `rk29_mux_api_set` compares it with `strcmp` (file `0x34698`) | `char *name` |
| `+0x04` | `offset` | `ldr r2, [r0, #4]` — the shift (file `0x34650`) | `const unsigned int offset` |
| `+0x08` | `mode` | `ldr r0, [r0, #8]` — the function value (file `0x34658`) | `unsigned int mode` |
| `+0x0c` | `premode` | `str r0, [r4, #0xc]` — the saved old value (file `0x346BC`) | `unsigned int premode` |
| `+0x10` | `mux_reg` | `ldr r3, [r0, #0x10]` — the GRF register pointer (file `0x34644`) | `const unsigned int mux_reg` |
| `+0x14` | `interleave` | `ldr r1, [r0, #0x14]` — the field width (file `0x3464C`) | `const unsigned int interleave` |
| `+0x18` | `flags` | the loop's "skip me" test (file `0x34710`) | `unsigned int flags` |

`VERIFIED` — the binary's record layout and the public tree's struct agree
field for field.

The public tree's `MUX_CFG(desc, reg, off, interl, mux_mode, bflags)`
(`iomux.h:703-712`) expands to exactly the same seven words, and every one
of the 178 entries is `MUX_CFG(name, GPIOxY, shift, 2, 0, DEFAULT)` —
**mode 0, flag `DEFAULT` (`0`, `iomux.h:477`)**.

### 2.1 The factory's write routine

`rk29_mux_set` (file `0x34644`, VA `0xC043C644`) is the whole algorithm:

```
ldr r3, [r0, #0x10]   ; the GRF register
mvn ip, #0
ldr r1, [r0, #0x14]   ; width
ldr r2, [r0, #4]      ; shift
mvn r1, ip, lsl r1    ; ~(~0 << width)   -> the field's mask
ldr r0, [r0, #8]      ; the new function
ldr ip, [r3]
bic r1, ip, r1, lsl r2 ; clear the field
orr r2, r1, r0, lsl r2 ; write the function in
str r2, [r3]
```

That is the public tree's `rk29_mux_set` (`iomux.c:224-238`) instruction for
instruction. `VERIFIED`.

### 2.2 The factory programs **nothing** from the table

`rk29_iomux_init` (file `0x346FC`) walks the table and skips every entry
whose `flags` word is 0 — and **all 178 entries have `flags = 0`**
(`DEFAULT`). The public tree says the same in words:
`if (rk29_muxs[i].flags != DEFAULT) rk29_mux_set(&rk29_muxs[i]);`
(`iomux.c`). The factory's `rk29_iomux_init` therefore performs **ten**
`rk29_mux_api_set` calls and nothing else:

* `GPIO2_A5` → UART1 TX, `GPIO2_A4` → UART1 RX (file `0x34754`, `0x34760`);
* `GPIO2_C0`…`GPIO2_C3` → SPI0 (files `0x3476C`…`0x34790`);
* `GPIO2_C4`…`GPIO2_C7` → SPI1 (files `0x3479C`…`0x347C0`).

All ten with function value **1**. `VERIFIED`.

**⇒ the factory never writes an iomux register for any of the five pins of
this mission** — and never writes one for the pad it reads as the power key.

---

## 3. The five pins, and the loader's recovery key

| what | GPIO | port / pin | name in the factory's table | iomux register | field bits | factory's value |
|---|---|---|---|---|---|---|
| panel power (active low) | 186 | 5 / 26 | `gpio5d2_pwm1_uart1sirin_name` | `GRF + 0x74` (`GPIO5H_CON`), physical `0x2000_8074` | 21:20 | **0 = GPIO** (table mode) |
| CABC enable | 152 | 4 / 24 | `gpio4d10_cputracedata10_name` | `GRF + 0x6c` (`GPIO4H_CON`), physical `0x2000_806c` | 17:16 | **0 = GPIO** (table mode) |
| VCOM control | 209 | 6 / 17 | *no entry* | **none** | — | no field |
| VCOM rail enable | 217 | 6 / 25 | *no entry* | **none** | — | no field |
| power key | 199 | 6 / 7 | *no entry* | **none** | — | no field |
| *(loader)* recovery key | 128 | 4 / 0 | *no entry* | **none** | — | no field |

`VERIFIED` for the registers, the bit positions and the values — the table
entries were read out of the binary and matched against the public tree.

Two naming quirks, stated so nobody "fixes" them:

* The factory (and the public tree) calls **GPIO4_D0** `GPIO4_D10` and
  **GPIO4_D1** `GPIO4_D32`; the names belong to the CPU-trace pins that
  share those pads (`GPIO4H_CPU_TRACE_DATA10 0`, `GPIO4H_CPU_TRACE_DATA32
  0`, `iomux.h:374-377`). The *register and shift* are what matter, and
  they are unambiguous: `GPIO4H_CON` covers pins 16–31, and the field of
  pin `p` starts at bit `2 * (p mod 16)` ⇒ pin 24 ⇒ bit 16.
* `GPIO6C76` / `GPIO6C54` are two more CPU-trace pads in the same
  register (bits 22 and 20).

### 3.1 The power key, specifically

`E-247` established that the power key is **GPIO 199 = `GPIO6_A7`**, read
active-low. `E-250` established that the loader's recovery key is
**`GPIO4_A0` = GPIO 128**. Both facts now have their mux answer:

* **GPIO 199 (`GPIO6_A7`)** — port 6 has **no iomux register at all**
  (§1.1), so the pad cannot be anything but a GPIO. The previous agent's
  open question "the mux name table has no `gpio4a0` entry" applies to
  `GPIO4_A0`, and the answer is the same: **port 4's `GPIO4L` register has
  no field for `A0`** (§1.1).
* What *is* programmable on any pad is its **pull**: the factory's
  `rk29_gpiolib_PullUpDown` (file `0x39510`) writes
  `GRF + (0x1e + port) * 4` — i.e. `GRF_GPIOx_PULL 0x0078 + 4 * port`
  (`iomux.h`), one bit per pin (1 = pull-up, 0 = pull-down). For the power
  key that is **`GRF + 0x90`, bit 7**; for `GPIO4_A0`, `GRF + 0x88`,
  bit 0. `VERIFIED` (the factory's code; the offsets agree with the public
  tree's `GRF_GPIOx_PULL` defines).

---

## 4. Why "0 = GPIO" is not a guess

Three independent readings, all from the factory's own bytes:

| call site | file | name | value | meaning |
|---|---|---|---|---|
| `rk29_backlight_io_init` | `0x4046C` | `gpio1b5_pwm0_name` | **1** | the *first* alternative → PWM0 |
| `rk29_backlight_pwm_suspend` | `0x403B4` | `gpio1b5_pwm0_name` | **0** | back to the GPIO |
| `rk29_i2c3_io_init` | `0x404CC`, `0x404D8` | `gpio2b5_uart3rtsn_i2c3scl_name`, `gpio2b4_uart3ctsn_i2c3sda_name` | **2** | the *second* alternative → I²C3 |
| `rk29_i2c2_io_init` | `0x404F8`, `0x40504` | `gpio5d4_i2c2scl_name`, `gpio5d3_i2c2sda_name` | **1** | the *first* alternative → I²C2 |
| `rk29_i2c1_io_init` | `0x40524`, `0x40530` | `gpio1a7_i2c1scl_name`, `gpio1a6_i2c1sda_name` | **1** | the *first* alternative → I²C1 |
| `rk29_sdmmc_set_iomux` | `0x40AD0`…`0x40B3C` | `gpio1d*_sdmmc0*_name` | **1** | the *first* alternative → SDMMC0 |
| `bcm4329_set_block` | `0x40BC0` | `gpio5d6_sdmmc1pwren_name` | **0** | back to the GPIO |
| `rk29_sdmmc_suspend` | `0x2A47F0` | `gpio2a2_sdmmc0detectn_name` | **0** | back to the GPIO |
| `host20_driver_probe` | `0x39C35C` | `gpio4a6_otg1drvvbus_name` | **1** | the *first* alternative → OTG1 VBUS |
| `dwc_otg_driver_probe` | `0x39C6B0` | `gpio4a5_otg0drvvbus_name` | **1** | the *first* alternative → OTG0 VBUS |

The names are `gpio<port><bank><pin>_<alt1>_<alt2>_name` — the **first**
token is always the GPIO, and the value `1` selects the *first* listed
alternative, `2` the second. The public tree spells the same thing out in
constants: `GPIO5H_GPIO5D2 0`, `GPIO5H_PWM1 1`, `GPIO5H_UART1_SIR_IN 2`,
`GPIO4H_GPIO4D10 0`, `GPIO4H_CPU_TRACE_DATA10 1`, `GPIO2B_GPIO2B5 0`,
`GPIO2B_UART3_RTS_N 1`, `GPIO2B_I2C3_SCL 2` (`iomux.h`). `VERIFIED`.

Note what is **not** in that list: **no call site ever programs a pin back
to GPIO at boot.** The factory's `gpio_request` → `gpio_direction_output`
→ `gpio_set_value` path touches only the GPIO block's `DDR` (`+0x04`) and
`DR` (`+0x00`) (`rk29_gpiolib_set`, file `0x394A0`;
`rk29_gpiolib_direction_output`, file `0x393C0`), and `gpio_request` has
**no** mux hook at all — the factory's `struct gpio_chip` (file `0x4E46BC`,
0x58-byte records) has no `request`/`free` slot, only
`direction_input`/`get`/`direction_output`/`set`/`to_irq`/`PullUpDown`/
`dbg_show`. `VERIFIED`.

---

## 5. The reset default — and the conclusion

**The GRF's iomux registers come out of reset holding 0, and 0 is the GPIO
function.** Therefore:

> **Our kernel does not have to write the mux. It must not.**

The chain, in the order it is established:

1. The factory's own mux table records **mode 0** (= GPIO) for **all 178**
   pins it knows. `VERIFIED`.
2. The factory's `rk29_iomux_init` **programs none of them** — it skips
   every entry whose flag is `DEFAULT` (§2.2). `VERIFIED`.
3. The factory then drives its panel's GPIOs — **186** (panel power, file
   `0x404A8`), **152** (CABC enable, file `0x400DC`), **209** (VCOM, file
   `0x40104`) — and reads its **power key 199** as a plain GPIO, with **no
   mux write anywhere in the path** (§4). `VERIFIED`.
4. ⇒ the registers still hold their power-on value when the factory's
   drivers run, and that value is the one the table records: **0 = GPIO**.
   `INFERRED` (strongly; the inference is over the factory's own code, not
   over a document).

The public tree agrees on the *encoding*; it does not publish a reset value
for the GRF, so the reset value itself stays `INFERRED` rather than
`VERIFIED` — see §7.

### 5.1 The risk, quantified

| pin | mux field exists? | can it be wrong after a reset? |
|---|---|---|
| 199 — power key | **no** (port 6) | **no risk** — nothing can be muxed there |
| 209 — VCOM control | **no** (port 6) | **no risk** |
| 217 — VCOM rail enable | **no** (port 6) | **no risk** |
| 186 — panel power | yes (`GRF + 0x74`, bits 21:20) | **small**: only if an earlier boot stage left `GPIO5_D2` on `PWM1` (1) or `UART1_SIR_IN` (2) |
| 152 — CABC enable | yes (`GRF + 0x6c`, bits 17:16) | **small**: only if an earlier boot stage left `GPIO4_D0` on `CPU_TRACE_DATA10` (1) |

The "earlier boot stage" is the ROM bootloader / U-Boot, which we do not
have. The **loader** — the stage our kernel actually boots from — does
**not** touch the iomux: `FlashBoot.dec.bin` contains the GRF base
`0x20008000` only inside a table of peripheral addresses (file `0x8C4`,
`0x1130`), and **no** literal for any register in `0x20008048…0x20008074`.
`VERIFIED`.

So the residual risk is confined to two pins and is **not** the risk this
question started from. A panel refresh would fail on a *mis-muxed* pin
186 or 152 only if U-Boot had moved them — and the factory's own kernel
runs after the same U-Boot and drives the same two pins without a mux
write, which is the strongest practical argument that U-Boot leaves them
alone.

### 5.2 What the firmware therefore does

* `crates/platform-rk29/src/bringup.rs` is **unchanged**: it keeps driving
  the GPIO data and direction registers only. A mux write there would be
  wrong (ADR 0009: no unverified MMIO writes) and unnecessary.
* `crates/platform-rk29/src/iomux.rs` carries the **map** (registers, bit
  positions, the GPIO function) and a `set_function()` primitive that is
  deliberately **not** called from the boot path. `read_function()` is the
  read that would close §7.
* `crates/platform-rk29/tests/iomux.rs` checks the exact GRF address, the
  exact bit pattern of a mux write, the refusal to write a pad with no
  field, and the reset default.

---

## 6. What the factory *does* program — for contrast

The factory programs iomux fields for: UART1 (`GPIO2_A4/A5`), SPI0/SPI1
(`GPIO2_C0`…`GPIO2_C7`), I²C0/1/2/3, SDMMC0/1, RMII/MII (Ethernet), the
OTG VBUS drives (`GPIO4_A5/A6`), UART0, UART2/3, and the PWM0 backlight
(`GPIO1_B5`). All of them are peripheral functions; **not one** is a panel
GPIO of this board. `VERIFIED` (the call-site table in §4 plus the ten
`rk29_iomux_init` calls).

---

## 7. What stays UNKNOWN — and the single measurement that settles it

| # | unknown | why | the one measurement |
|---|---|---|---|
| 1 | the GRF's **hardware reset value** of `GPIO4H_CON` / `GPIO5H_CON` | no RK2906 TRM is published (`E-099`) and the public RK29 tree states no reset value for the GRF; the "0 = GPIO" conclusion is an inference over the factory's own behaviour (§5) | **read `GRF + 0x74` and `GRF + 0x6c` once, at boot, before driving anything.** If bits 21:20 of `0x74` and bits 17:16 of `0x6c` read `00`, the pins are GPIOs and nothing is missing. `iomux::read_function()` is exactly that read. |
| 2 | whether the ROM bootloader / U-Boot leaves `GPIO5_D2` or `GPIO4_D0` on a peripheral function | U-Boot is not on this board and is not in any image we hold; the loader does not touch the iomux (§5.1) | the same single read (it settles both pins at once); a second, independent check would be the U-Boot binary itself, if it is ever recovered |
| 3 | the **pull** of GPIO 199 (`GPIO6_A7`) on this board | the pull register is at a known address (`GRF + 0x90`, bit 7) but the factory's board init never configures it for this pad | read `GRF + 0x90` at boot — bit 7 set means pull-up |

None of the three blocks the panel refresh: #1 and #2 are settled by the
same read, and #3 only decides whether the power key needs an external
pull.

---

## 8. Sources

**Factory kernel** (`research/device/rkflashtool/kernel-from-device.bin`,
sha256 `8d4c01a8…74b5c`; VA = file offset + `0xC0408000`):

| what | file offset | VA |
|---|---|---|
| `rk29_mux_set` | `0x34644` | `0xC043C644` |
| `rk29_mux_api_set` | `0x34670` | `0xC043C670` |
| `rk29_iomux_init` | `0x346FC` | `0xC043C6FC` |
| the mux table (178 × `0x1C` bytes) | `0x4DF3D0` | `0xC08E73D0` |
| the gpiochip table (7 × `0x58` bytes) | `0x4E46BC` | `0xC08EC6BC` |
| `rk29_gpiolib_direction_output` | `0x393C0` | `0xC04413C0` |
| `rk29_gpiolib_get` | `0x39470` | `0xC0441470` |
| `rk29_gpiolib_set` | `0x394A0` | `0xC04414A0` |
| `rk29_gpiolib_PullUpDown` | `0x39510` | `0xC0441510` |
| `rk29_iomux_init` called from `machine_rk29_board_init` | `0x6424` | `0xC040E424` |

**Public RK29 tree** (Rockchip RK2918 Linux 3.0.8, commit
`39c3d4980d3a7451d5d7e0d7f64feb03f5516d72`, mirrored at
`github.com/DJNoXD/rockchip-kernel-rk2918`):

* `arch/arm/mach-rk29/include/mach/iomux.h` — `DEFAULT 0` (line 477), the
  twelve register offsets (lines 480-491), the per-pin function constants
  (lines 21-473), the pull registers (lines 695-701), `MUX_CFG` and
  `struct mux_config` (lines 703-722).
* `arch/arm/mach-rk29/iomux.c` — the 178-entry `rk29_muxs[]` table,
  `rk29_mux_set` (lines 224-238), `rk29_iomux_init` (the
  `flags != DEFAULT` test), `rk29_mux_api_set`.
* `arch/arm/mach-rk29/include/mach/rk29_iomap.h:123-125` — `RK29_GRF_BASE`,
  `RK29_GRF_PHYS 0x20008000`.

**Repository artefacts**: `crates/platform-rk29/src/iomux.rs` (new),
`crates/platform-rk29/tests/iomux.rs` (new),
`crates/platform-rk29/src/bringup.rs` (unchanged),
`research/EVIDENCE-INDEX.md` (`E-247`, `E-250`).
