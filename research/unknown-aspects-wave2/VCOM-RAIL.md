# The VCOM rail: the TPS65185 over I²C, as the factory kernel drives it
# teXet TB-176FL — wave 2

Status: **research-grade, evidence-backed**. Nothing was flashed, no device
was touched, no firmware source was modified.

Confidence labels follow `research/EVIDENCE-INDEX.md`: `VERIFIED` for bytes
read directly out of the recovered factory kernel, `CORROBORATED` where an
external datasheet confirms them, `INFERRED` where the code implies but does
not prove a value, and `UNKNOWN` where the fact cannot be settled without the
device, its schematic, or a measurement.

Companion documents: `research/unknown-aspects/TPS65185-POWER-CHAIN.md` (the
power chain), `research/unknown-aspects-wave2/TPS65185-REGS.md` (the register
residues), `research/kernel/BOARD-CONFIG.md` (the board's own tables),
`research/eink/wave3/EBC-BRINGUP.md` (the panel's power-up).

---

## 1. Sources and how to read the offsets

The source is the recovered factory kernel
`research/device/rkflashtool/kernel-from-device.bin` (sha256 `8d4c01a8…`,
5 339 176 bytes — byte-identical to the `kernel_0.Image` the tools carve out
of `teXet_TB-176FL_firmware_v1.0.img`).

Every offset in this note is a **kernel-file offset**. The virtual address of
a function is `offset + 0xC0408000` (`research/kernel/BOARD-CONFIG.md` §1,
measured, not assumed).

The VCOM driver lives in the factory's own file
`drivers/regulator/pmic-tps65185-i2c.c` (string at file `0x47867`); the
driver calls itself *papyrus* — its two regulators are `papyrus-pwr` and
`papyrus-vcom-ctl` (strings at `0x47ACD` and `0x47AD9`).

---

## 2. The part, the bus, the controller

| fact | value | evidence | label |
|---|---|---|---|
| part | TI TPS65185 ("papyrus") | driver file string `0x47867`; the live probe prints `TPS65185r1p2` (`E-184`) | VERIFIED |
| I²C address | `0x68` | the driver's own address byte, file `0x4FBF38`; the board's client record, file `0x1EB28` | VERIFIED |
| I²C adapter | **1** (`i2c-1`) | `bl i2c_get_adapter` with `r0 = 1`, file `0x1A4198` | VERIFIED |
| controller | physical **`0x2005_4000`** | the factory's own platform-resource table, file `0x4DF0DC` | VERIFIED |
| controller IRQ | 74 (`0x4A`) | the same table, file `0x4DF0F8` | VERIFIED |
| the part is used | `is_use_tps85185()` → `mov r0, #1` | file `0x19D538` | VERIFIED |

The four I²C controllers' physical bases, from the factory's own resource
table (32-byte blocks: `mem start`, `mem end`, `IORESOURCE_MEM`, then the IRQ
resource):

| controller | physical | file | IRQ | file |
|---|---|---|---|---|
| I²C0 | `0x2002_C000` | `0x4DF0A4` | 73 | `0x4DF0C0` |
| **I²C1** | **`0x2005_4000`** | **`0x4DF0DC`** | **74** | **`0x4DF0F8`** |
| I²C2 | `0x2005_8000` | `0x4DF114` | 75 | `0x4DF130` |
| I²C3 | `0x2005_C000` | `0x4DF14C` | 55 | `0x4DF168` |

⚠ Two oddities in that table, stated so nobody "fixes" them: the block
*before* I²C0 is the ADC (`0x2006_C000`, file `0x4DF06C`) with IRQ 72, while
the public tree's `IRQ_I2C0` is also 72 — the factory's numbers are shifted
by one against the tree's — and I²C3's IRQ is 55, out of the run. The
**bases** are consistent with the tree for all four controllers; the IRQ
numbers are reported exactly as the factory's table has them, and only the
base is used by this project. `INFERRED` for the IRQ's meaning.

The platform devices are `rk29_i2c.0` … `rk29_i2c.3` (file `0x4E10B0`
onwards; the platform data names them `i2c0` … `i2c3`, file `0x4E3180` on).

⚠ **The iomap table does not hold the I²C controllers.** `rk29_io_desc`
(file `0x1E908`, 16-byte rows `{virtual, physical >> 12, size, flags}`) has
**24 rows**, and only row 23 is an I²C controller: file `0x1EA78`, virtual
`0xFED5C000` ↔ physical `0x2005C000` — that is **I²C3**. The other three
bases are *not* in the table; they live in the platform-resource table
above. (The public RK2918 tree agrees on all four: `RK29_I2C1_PHYS =
0x20054000`, `research/rk29-reference/RK2918-PERIPHERAL-MAP.md` §1f — but the
value used by the driver is the factory's own.)

**Which bus is which.** The board's static client table puts the TPS65185 on
"bus 2", but that column is the *registration order*, not the kernel's
`i2c-N` (`E-184`). The driver itself asks for adapter **1** (file
`0x1A4198`), and the live device lists the part as `1-0068` (with the OEM's
`encrypt` device as `1-003d`). The touch is on `i2c-2`, the RTC on `i2c-0`,
the ACT8931 on `i2c-3`. **The rail is on I²C1 — physical `0x2005_4000`.**

---

## 3. The register map

Every register number below is the number the factory's own code passes to
`papyrus_hw_setreg` / `papyrus_hw_getreg`.

| reg | factory's use | file | label |
|---|---|---|---|
| `0x00` | TMST_VALUE — the temperature, read as a **signed** byte | `0x1A43D4` | VERIFIED |
| `0x01` | ENABLE — the rail's on/off mask | `0x1A45B4` | VERIFIED |
| `0x03` | VCOM1 — the low eight bits of the VCOM code | `0x1A4494` | VERIFIED |
| `0x04` | VCOM2 — bit 8 of the code, plus bit 6 on every program | `0x1A44A8` | VERIFIED |
| `0x07` | INT_STATUS1 — polled while the VCOM settles | `0x1A44EC` | VERIFIED |
| `0x0D` | TMST1 — written `0x80` to start a conversion | `0x1A4370` | VERIFIED |
| `0x0F` | the power-good status the factory's `power_ack` reads; `(v & 0xFA) == 0xFA` is success, so `0xFA` is good and `0x00` is down | `0x1A42BC` (read), `0x1A42E0`–`0x1A42EC` (the rule) | VERIFIED |
| `0x10` | REVID — the chip id, read at probe | `0x1A4094` | VERIFIED |
| `0x02` | VADJ — the factory only *caches* `0x03` for it and never writes it | `0x1A40EC` | VERIFIED (the cache) / CORROBORATED (the register number) |

What the *bits* mean is datasheet-side and **not** verified here:

* the name of INT_STATUS1 bit 0 — `UNKNOWN` (the factory waits for it and
  treats it as "the VCOM settled", but Board42 set it while `0x0F` read `0x00`
  — the rails **down** — so it is not a rail-good flag, `E-405`);
* the meaning of VCOM2 bit 6 — `UNKNOWN` (the factory sets it on every program
  and the update is what bit 0 reports; whether the chip clears it is the byte
  Board46 reads back, `E-405`);
* which rails the ENABLE bits select, and whether `0xAF` is the right subset
  for this PCB — `UNKNOWN` (`Q-007`, `docs/hardware/POWER-TREE.md`);
* the millivolt value behind each of the five VCOM presets — `UNKNOWN`
  (they are chosen through the OEM's `encrypt` device, not as constants).

---

## 4. The wire format

The factory never speaks SMBus; it builds `struct i2c_msg` arrays and calls
`i2c_transfer` on the **adapter** (`ldr r0, [r6]` — the adapter pointer the
probe stored at file `0x1A41A0`).

* **Write** (`papyrus_hw_setreg`, file `0x1A3EB4`): one message, **two
  bytes** — the register number then the value (`strh r3, [sp, #8]` with
  `r3 = 2` at file `0x1A3EEC`, the buffer pointer at `0x1A3F08`, the call at
  `0x1A3F0C`).
  → `S 0x68 <reg> <value> P`
* **Read** (`papyrus_hw_getreg`, file `0x1A3FB8`): **two** messages in one
  `i2c_transfer` — write the register number, then read one byte with the
  read flag (`strh ip, [sp, #0x22]` = 1 at file `0x1A4004`).
  → `S 0x68 <reg> Sr 0x68 <byte> P` (repeated START, **not** a STOP in
  between).

The address byte itself is read from the driver's own table
(file `0x4FBF38` = `0x68`), not hard-coded in the transfer.

---

## 5. The sequences, instruction by instruction

### 5.1 Probe — `papyrus_probe`, file `0x1A40C4`

| # | what | file |
|---|---|---|
| 1 | the driver allocates its private object | `0x1A40D8` |
| 2 | `priv[0x0A] = 0x03` (the VADJ selector) | `0x1A40EC` |
| 3 | `priv[0x10] = 0xE1` (UPSEQ0), `priv[0x11] = 0x55`, `priv[0x12] = 0x1B`, `priv[0x13] = 0xC0` — **cached only, never written to the chip** | `0x1A40F4`–`0x1A410C` |
| 4 | `priv[0x44] = board value` — the power-off settle delay | `0x1A4110` |
| 5 | `gpio_request(0xD9, "papyrus-pwr")`, `gpio_request(0xD1, "papyrus-vcom-ctl")` | `0x1A4130`, `0x1A4140` |
| 6 | `gpio_direction_output(217, 1)` | `0x1A4168` |
| 7 | `msleep(0x6E)` = **110 ms** | `0x1A4170` |
| 8 | `gpio_direction_output(217, 1)` again | `0x1A417C` |
| 9 | `gpio_direction_output(209, 1)` | `0x1A4188` |
| 10 | `msleep(0x32)` = **50 ms** | `0x1A4190` |
| 11 | `i2c_get_adapter(1)` → the adapter is stored in `priv[0x00]` | `0x1A4198`, `0x1A41A0` |
| 12 | read REVID (`0x10`), print `papyrus: detected device with ID=%02x (TPS6518%dr%dp%d)` | `0x1A41C0`, `0x1A41E4` |
| 13 | `priv[0x08] = 0` — the cached ENABLE mask | `0x1A41E8` |
| 14 | **write ENABLE (`0x01`) = `0x00`** | `0x1A41F8` |

`tps65185_probe` (file `0x1A46D8`) calls the probe and then
`papyrus_hw_power_req(priv, 1)` (file `0x1A4734`) — so **the rail comes up at
probe time**, and the global enable flag `+0xA4` is set (file `0x1A473C`).
`tps65185_probe_after_ebc` (file `0x1A426C`, called from the EBC driver's
probe at file `0x19C484`) probes again and sets the same flag (file
`0x1A429C`).

### 5.2 Power on — `papyrus_hw_power_req(priv, 1)`, file `0x1A4570`

| # | what | file |
|---|---|---|
| 1 | `gpio_direction_output(217, priv[0x48])` — `priv[0x48] = 1`, so **217 high** | `0x1A4590` |
| 2 | `msleep(10)` | `0x1A4598` |
| 3 | `priv[0x08] |= 0x20` — the cached mask gets the rail bit | `0x1A45A8` |
| 4 | **write ENABLE = `priv[0x08]`** — `0x20` on a fresh part | `0x1A45B4` |
| 5 | `priv[0x08] = 0xAF` | `0x1A45CC` |
| 6 | **write ENABLE = `0xAF`** | `0x1A45D8` |
| 7 | **read ENABLE back**, and the I²C status is polled | `0x1A4600` |

### 5.3 Power off — `papyrus_hw_power_req(priv, 0)`, file `0x1A4570`

| # | what | file |
|---|---|---|
| 1 | `priv[0x08] = 0x6F` | `0x1A4608` |
| 2 | **write ENABLE = `0x6F`** | `0x1A4618` |
| 3 | `msleep(priv[0x44])` — the board's settle delay | `0x1A4620`–`0x1A4624` |
| 4 | `priv[0x08] &= ~0x20` → `0x4F` | `0x1A4634` |
| 5 | **write ENABLE = `0x4F`** | `0x1A463C` |
| 6 | *suspend only:* `gpio_direction_output(217, !priv[0x48])` → **217 low** | `0x1A4650`–`0x1A4660` |

`tps65185_power_set` (file `0x1A46A8`) gates all of this on the global flag
`+0xA4` (file `0x1A46B0`).

**The settle delay.** `priv[0x44]` comes from the board's global at `+0x90`
(file `0x1A4110`): `if (board_value == -1) board_value += 0x65` (file
`0x1A411C`–`0x1A4120`). The global lives in the **BSS** (it is above the end
of the image) and **nothing in the kernel writes it** — the only `str` to an
offset `+0x90` in the whole image is in a data table, not in code. So the
value read at probe time is **0 ms**, and the factory's own 100 ms fallback
never triggers. `INFERRED` (the value); `VERIFIED` (the arithmetic and the
absence of a writer).

### 5.4 Program the VCOM — `tps65185_vcom_set(level)`, file `0x1A4424`

| # | what | file |
|---|---|---|
| 1 | the global flag `+0xA4` must be non-zero, else the call returns early | `0x1A4448`–`0x1A4458` |
| 2 | `gpio_direction_output(217, 1)` | `0x1A446C` |
| 3 | `msleep(10)` | `0x1A4474` |
| 4 | `papyrus_set_vcom_voltage(level)` computes the two register images | `0x1A4484` |
| 5 | **write VCOM1 (`0x03`) = `priv[0x0B]`** | `0x1A4494` |
| 6 | **write VCOM2 (`0x04`) = `priv[0x0C]`** | `0x1A44A8` |
| 7 | `priv[0x0C] |= 0x40` | `0x1A44B4`, `0x1A44B8` |
| 8 | **write VCOM2 = `priv[0x0C] \| 0x40`** | `0x1A44C4` |
| 9 | **poll INT_STATUS1 (`0x07`)** — read, `msleep(50)`, test bit 0 | `0x1A44D4`, `0x1A44E0`, `0x1A44F4` |
| 10 | the loop repeats **while bit 0 is clear** and leaves **when bit 0 is set** (`tst r3, #1` / `beq` back into the poll) | `0x1A44F4`, `0x1A44F8` |
| 11 | `gpio_direction_output(217, 0)` | `0x1A4504` |
| 12 | `msleep(10)` | `0x1A450C` |
| 13 | `gpio_direction_output(217, 1)` | `0x1A4518` |
| 14 | `msleep(10)` | `0x1A4520` |
| 15 | **read VCOM1 and VCOM2 back**; the result is the I²C status, not the values | `0x1A4530`, `0x1A4544` |

⚠ **The poll has no timeout** — the factory loops forever if bit 0 never
arrives (file `0x1A44F8`). `VERIFIED`.

⚠ **Correction to `TPS65185-POWER-CHAIN.md` §4D step 6** (and to
`TPS65185-REGS.md` §2.4): the factory waits for INT_STATUS1 bit 0 to become
**set**, not to become clear. The instruction pair is `tst r3, #1`
followed by `beq` **back into** the read — the branch is taken while the bit
is clear. The old note read the branch the other way round.

### 5.5 The VCOM number — `papyrus_set_vcom_voltage`, file `0x1A3C90`

```
rsb   r0, r1, #0        ; r0 = -level                (file 0x1A3C98)
mov   r1, #0xa          ;                            (file 0x1A3C9C)
bl    __divsi3          ; r0 = (-level) / 10         (file 0x1A3CA0)
ubfx  r3, r0, #8, #1    ; r3 = bit 8 of the quotient (file 0x1A3CA4)
strb  r0, [r4, #0xb]    ; VCOM1 = the low byte       (file 0x1A3CA8)
strb  r3, [r4, #0xc]    ; VCOM2 = bit 8              (file 0x1A3CAC)
```

The signed division truncates towards zero. What is `level`? The OEM's ioctl
handler (file `0x2798D8`–`0x2798FC`) computes it:

```
ldrh  sl, [r0]          ; sl = the first u16 of the argument   (file 0x2798D8)
ldrh  r0, [sb]          ; r0 = the second u16                   (file 0x2798DC)
smulbb sl, sl, #10      ; sl *= 10                              (file 0x2798E0)
smulbb r3, r0, #1000    ; r3  = second * 1000                   (file 0x2798E8)
add   sl, sl, r3        ; sl  = second*1000 + first*10          (file 0x2798F0)
rsb   r0, sl, #0        ; level = -sl  (millivolts)             (file 0x2798F8)
bl    tps65185_vcom_set                                           (file 0x2798FC)
```

So the argument carries **whole volts** and **tenths of a volt**, and the
driver's own arithmetic turns them into millivolts — `level = -(volts * 1000
+ tenths * 10)` — which the VCOM function divides by ten. **The register code
is therefore `volts * 100 + tenths`, in units of 10 mV** — and 511 is the top
of the TPS65185's 9-bit VCOM amplifier, i.e. 5.11 V (`CORROBORATED`,
datasheet). 4.70 V is the code 470: VCOM1 = `0xD6`, VCOM2 = `0x01`.

`VERIFIED` for the arithmetic and for the split into the two registers;
`CORROBORATED` for "code × 10 mV = the rail voltage"; the *naming* of the two
u16 fields in the ioctl argument is `UNKNOWN`.

---

## 6. The panel power-off path — where the VCOM rail has to come down

The factory's panel power sequence is `ebc_power_set` (file `0x19D18C`), and
**the rail comes down first**:

| # | what | file |
|---|---|---|
| 1 | `is_use_tps85185()` → 1 on this board | `0x19D1FC`, `0x19D538` |
| 2 | **power on:** `tps65185_power_set(1)` → the whole of §5.2 | `0x19D244` |
| 3 | then the board's own `power_on` hook (GPIO 152 high, GPIO 209 high, the GRF bus mux) | `0x19D2B0` → `0x40094` |
| — | — | — |
| 4 | **power off:** `tps65185_power_set(0)` → the whole of §5.3 | `0x19D354` |
| 5 | then the board's `power_off` hook: GPIO 186 **high** (the panel's power line is active low), the GRF bus mux cleared, the LCDC clock off | `0x19D370` → `0x40158` |
| 6 | and, *in the suspend path only*, GPIO 152 low, **GPIO 217 low**, GPIO 209 low | `0x40220`, `0x40244`, `0x4026C` |
| 7 | `ebc_clocks_disable` | `0x19D378` |

**The rule this yields:** the VCOM rail is taken down **before** the panel's
power lines move, and the enable line (GPIO 217) goes low only on the
suspend path — in the normal path the rail is brought down by the **ENABLE**
writes (`0x6F` then `0x4F`) alone. `VERIFIED`.

Our own kernel's tear-down (`crates/platform-rk29/src/bringup.rs`,
`tear_down_ops`) drives **all three** panel pins (186 high, 152 low, 209
low), which is *more* than the factory does in the normal path — so the
factory's order is the one to copy: **the VCOM rail first, the pins after.**
The driver in `crates/platform-rk29/src/vcom.rs` therefore exposes
`power_off()` as a separate step, to be called before
`bringup::tear_down()`.

---

## 7. What the driver implements, and where it differs

`crates/platform-rk29/src/vcom.rs` reproduces §5.1–§5.5 over three seams
(the crate's existing `touch::I2cHal` for the bus, plus a small `Gpio` and
`Delay` trait), so that the whole sequence is checkable on the host.

Two deliberate departures from the factory:

1. **The poll is bounded** — 32 reads (`MAX_VCOM_POLL_TRIES`), then
   `VcomError::Timeout`. The factory loops forever.
2. **The voltage is entered in millivolts** (`vcom_code_from_mv`) — the
   factory's arithmetic is kept verbatim in `vcom_code(level)`, but the ioctl's
   signed value is an easy thing to get wrong.

The GPIO half has an MMIO binding (`BusGpio`, over the crate's own
`bringup::Bus` seam). The **I²C controller itself is not implemented here**:
its MMIO binding needs the crate's `backend` module (not this change's
scope) and the GIC interrupt path. Its verified facts are in §2, and its
register offsets were read out of the factory's own driver for whoever
implements it:

| offset | what | where (file) |
|---|---|---|
| `+0x00` | the data byte on the way out / the target address on the way in | `0x28761C`, `0x2878B8` |
| `+0x04` | the data byte on the way in | `0x287594` |
| `+0x14` | the interrupt mask (cleared at init) | `0x2873EC` |
| `+0x18` | cleared at init and before a transfer | `0x2873F8`, `0x28789C` |
| `+0x1C` | the command register: `5` = address phase, `4` = data phase | `0x2878E0`, `0x287640` |
| `+0x20` | the status register: bit 0 = busy, bit 1 = NACK | `0x2878F4`, `0x287654` |
| `+0x24` | the control register: bit 2/3 = enable/ack, bit 4 = read | `0x2878A8`, `0x287628` |
| `+0x28` | the enable register: bit 7 = reset, bit 6 = enable | `0x2873C0`, `0x287410` |

---

## 8. What stays unknown, and the one measurement that would settle it

| # | unknown | the single measurement that settles it |
|---|---|---|
| 1 | the meaning of INT_STATUS1 bit 0 and of VCOM2 bit 6 | read the TPS65185 datasheet's register 7 and 4 descriptions against a scope on the VCOM pin |
| 2 | which rails the ENABLE bits select, and whether `0xAF`/`0x4F` are the right subsets for this PCB | a schematic of the panel's power rail (or a meter on VGH/VGL while the rail is toggled) |
| 3 | the millivolts behind the factory's five VCOM presets | one scope capture of the VCOM pin while user space walks the presets through the `encrypt` ioctl |
| 4 | the settle delay of the power-off path (0 ms as the board has it, 100 ms as the factory's fallback) | one power-off capture with the VCOM scope, reading the delay between the two ENABLE writes and the rail's collapse |
| 5 | the polarity of the panel's power line (GPIO 186 low = powered) and of the CABC line (GPIO 152) | one meter on the panel's supply while the factory's power-off runs (`E-241` states GPIO 186 low = powered; the board hook drives it high to power down) |
| 6 | whether the `0x6F → 0x4F` pair is the right way to stop the VCOM amplifier, or whether the rail needs the enable line low as well | one power-off capture with the VCOM scope, comparing the rail's collapse with and without GPIO 217 going low |

---

## 9. Reproducing this

```bash
# the kernel, the symbol table and the disassembler the notes use
python3 tools/kernel-recover/recover_factory_kernel.py \
    research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img /tmp/texet-work
python3 tools/kernel-recover/disasm.py c05ac424 0x14c   # tps65185_vcom_set
python3 tools/kernel-recover/disasm.py c05ac570 0x138   # papyrus_hw_power_req
python3 tools/kernel-recover/disasm.py c05abc90 0x28    # papyrus_set_vcom_voltage
python3 tools/kernel-recover/disasm.py c05abeb4 0xac    # papyrus_hw_setreg
python3 tools/kernel-recover/disasm.py c05abfb8 0xd8    # papyrus_hw_getreg
python3 tools/kernel-recover/disasm.py c05a518c 0x1f0   # ebc_power_set
python3 tools/kernel-recover/disasm.py c0448158 0x130   # ebc_power_off (board hook)
```

The driver's own host tests are `crates/platform-rk29/tests/vcom.rs`; they
run against a fake I²C bus that records the exact register traffic.

Cross-refs: `E-043b`, `E-047`, `E-112`, `E-169`, `E-171`, `E-174`, `E-184`,
`E-240`, `E-241`, `Q-003`, `Q-007`, `C-6`, `C-7`, `C-21`.
