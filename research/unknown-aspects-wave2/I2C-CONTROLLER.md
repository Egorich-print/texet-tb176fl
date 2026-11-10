# The I²C controller: the RK29 I²C behind the panel's VCOM rail
# teXet TB-176FL — wave 2

Status: **research-grade, evidence-backed**. Nothing was flashed, no device
was touched, no firmware source was modified.

Confidence labels follow `research/EVIDENCE-INDEX.md`: `VERIFIED` for bytes
read directly out of the recovered factory kernel (or read live off the
running board), `CORROBORATED` where an independent source confirms them,
`INFERRED` where the code implies but does not prove a value, and
`UNKNOWN` where the fact cannot be settled without the device, its
schematic, or a measurement.

Companion documents: `research/unknown-aspects-wave2/VCOM-RAIL.md` (the
rail that rides on this bus), `research/kernel/BOARD-CONFIG.md` (the
board's own tables), `research/device/LIVE-CONSOLE-FACTS.md` §2 (the live
`/proc/iomem` and `/proc/interrupts`).

---

## 1. Sources and how to read the offsets

The source is the recovered factory kernel
`research/device/rkflashtool/kernel-from-device.bin` (sha256 `8d4c01a8…`,
5 339 176 bytes — byte-identical to the `kernel_0.Image` the tools carve
out of `teXet_TB-176FL_firmware_v1.0.img`).

Every offset in this note is a **kernel-file offset**. The virtual address
of a function is `offset + 0xC0408000` (`research/kernel/BOARD-CONFIG.md`
§1, measured, not assumed).

The controller's driver is in the image under its Rockchip names:

| function | virtual address | file offset |
|---|---|---|
| `rk29_i2c_probe` | `0xC068FB80` | `0x287B80` |
| `rk29_i2c_init_hw` | `0xC068F3AC` | `0x2873AC` |
| `rk29_i2c_clockrate` | `0xC068F284` | `0x287284` |
| `rk29_i2c_xfer` | `0xC068F6AC` | `0x2876AC` |
| `rk29_i2c_send_msg` | `0xC068F5E8` | `0x2875E8` |
| `rk29_i2c_recv_msg` | `0xC068F544` | `0x287544` |
| `rk29_wait_event` | `0xC068F4BC` | `0x2874BC` |
| `rk29_i2c_irq` | `0xC068FEC4` | `0x287EC4` |

---

## 2. The four controllers

| adapter | device | physical base | file (MEM entry) | IRQ | file (IRQ entry) | label |
|---|---|---|---|---|---|---|
| `i2c-0` | `rk29_i2c.0` | `0x2002_C000` | `0x4DF0A4` | 72 | `0x4DF088` | VERIFIED |
| **`i2c-1`** | **`rk29_i2c.1`** | **`0x2005_4000`** | **`0x4DF0DC`** | **73** | **`0x4DF0C0`** | VERIFIED |
| `i2c-2` | `rk29_i2c.2` | `0x2005_8000` | `0x4DF114` | 74 | `0x4DF0F8` | VERIFIED |
| `i2c-3` | `rk29_i2c.3` | `0x2005_C000` | `0x4DF14C` | 75 | `0x4DF130` | VERIFIED |

**Only `i2c-1` is needed here.** It is the bus the TPS65185 hangs off: the
factory's VCOM probe asks for adapter **1** (`i2c_get_adapter(1)`, file
`0x1A4198`), and the live board lists the part as `1-0068` (`E-184`).
The other three are context.

### 2.1 The bases — two independent verifications

1. **The factory's own platform-resource table.** Each controller's
   resource block carries one `IORESOURCE_MEM` entry (`0x200`) — the
   window the driver maps: `platform_get_resource(pdev, IORESOURCE_MEM, 0)`
   (file `0x287C4C`) → `__arm_ioremap` (file `0x287C9C`) → the window base
   stored at `dev->base` (file `0x287CA4`). The MEM entries sit at file
   `0x4DF06C` (the ADC), `0x4DF0A4`, `0x4DF0DC`, `0x4DF114`, `0x4DF14C`,
   `0x4DF184` (the SDMMC).
2. **The running board.** `/proc/iomem` reads `rk29_i2c.0 0x2002C000`,
   `rk29_i2c.1 0x20054000`, `rk29_i2c.2 0x20058000`,
   `rk29_i2c.3 0x2005C000`; `/proc/interrupts` gives them IRQ
   72/73/74/75 (`E-181`, `research/device/LIVE-CONSOLE-FACTS.md` §2).

The **public RK2918 tree** agrees on all four bases
(`research/rk29-reference/RK2918-PERIPHERAL-MAP.md` §1f) — that is
`CORROBORATED`, and it is *not* the source of the numbers used here.

⚠ **The iomap table holds only `i2c-3`.** `rk29_io_desc` (file `0x1E908`,
24 rows of 16 bytes `{virtual, physical >> 12, size, flags}`) has **24
rows**, and only row 23 is an I²C controller: file `0x1EA78`, virtual
`0xFED5C000` ↔ physical `0x2005C000` — that is **`i2c-3`**. The other
three bases are *not* in the table; they live in the platform-resource
table above. (`VCOM-RAIL.md` §2 quotes this row at file `0x1EA88`; the row
is at `0x1EA78` — `0x1EA88` is not a table row at all. The **virtual and
physical addresses** it quotes are right.)

### 2.2 The IRQ pairing — a correction to `VCOM-RAIL.md` §2

The factory's resource list is **28 bytes per resource**, and one device's
block is laid out as

```
+0x00  the IORESOURCE_IRQ entry   (start = end = the IRQ number)
+0x1C  the IORESOURCE_MEM entry   (start = the base, end = base + 0xFFF)
```

Reading the MEM entry of one device together with the IRQ entry of the
*next* one shifts every interrupt by one. That is how
`research/unknown-aspects-wave2/VCOM-RAIL.md` §2 ends up with
`0x2005_4000 ↔ IRQ 74`: **74 is `i2c-2`'s interrupt** (`0x2005_8000`, file
`0x4DF0F8`). The pairing that matches the running kernel is the one in the
table above: **`i2c-1` = `0x2005_4000`, IRQ 73** (the IRQ word at file
`0x4DF0C0`).

The board's device table agrees on the order and on the adapter numbers:
the four `rk29_i2c` rows of the platform-device table (file `0x4DE4C0`,
stride `0xC0`, the driver name at `+0x40`, the device id at `+0x44`) carry
the platform data at `+0x90`, and that platform data (files `0x4E5028`,
`0x4E5044`, `0x4E5060`, `0x4E507C`) begins with the **adapter number**
`0, 1, 2, 3` and holds the pin-mux routine `rk29_i2c0_io_init` …
`rk29_i2c3_io_init` at `+0x14` — i.e. the platform data of row *N* is
row *N*'s. The live boot log closes it:
`rk29_i2c rk29_i2c.1: i2c-1: RK29 I2C adapter.`
(`research/boot/live/factory-boot-20261109.txt` line 71) — the adapter
number is the device id.

### 2.3 Which base is which — the public tree, for the record

`RK29_I2C0_PHYS = 0x2002C000`, `RK29_I2C1_PHYS = 0x20054000`,
`RK29_I2C2_PHYS = 0x20058000`, `RK29_I2C3_PHYS = 0x2005C000`
(`CORROBORATED` — the public RK2918 tree). The factory's own table gives
the same four numbers in the same order, so the two mappings agree; the
factory's is the one used.

---

## 3. The register map

Offsets are relative to the window base (`dev->base`). The **register
names** are datasheet-side and stay `UNKNOWN`; the table gives what the
factory's code *does* with each offset.

| offset | the factory's use | evidence | label |
|---|---|---|---|
| `0x00` | the byte that goes **out** — the address byte in the address phase, the data byte in the data phase | `str r3, [r2]` file `0x2878B8`; `str r2, [r3]` file `0x28761C` | VERIFIED |
| `0x04` | the byte that comes **in** | `ldr r2, [r2, #4]` file `0x287594` | VERIFIED |
| `0x14` | the interrupt enable: `0` at init, `\| 0x83` while a phase runs, `0` again at the end | file `0x2873F0`, `0x2874E4`, `0x287AC0` | VERIFIED |
| `0x18` | the event flags: cleared before a transfer; bit 0 = the master **sent** a byte, bit 1 = the master **received** a byte, bit 7 = an error | file `0x28789C`, `0x287F24`, `0x287F34`, `0x287EFC` | VERIFIED |
| `0x1C` | the phase command: `5` = the address phase, `4` = the data phase, `6` = the STOP; bit 1 read back = the last command finished | file `0x2878E0`, `0x287640`, `0x287A80`, `0x287A9C` | VERIFIED |
| `0x20` | the status: bit 0 = the bus is busy, bit 1 = the client did not acknowledge | file `0x287874`, `0x2878F4`, `0x287654` | VERIFIED |
| `0x24` | the control: bit 2 = the controller is on, bit 3 = the direction (1 = write, 0 = read), bit 4 = the STOP bit | file `0x2878A8`, `0x287604`, `0x287560`, `0x2875B8` | VERIFIED |
| `0x28` | the enable: bit 6 = the controller runs, bit 7 = the reset, bits 5:0 = the clock divider | file `0x28740C`, `0x2873C0`, `0x287338` | VERIFIED |

⚠ `VCOM-RAIL.md` §7 quotes `+0x1C` for the *status* and `+0x18` for the
"cleared at init" register. The binary says otherwise: **the register
cleared at init (file `0x2873F8`) is `0x1C`**, and `0x1C` is also the
command register (`5`/`4`/`6`). `0x18` is the **event** register — the one
the factory's interrupt handler reads and clears. The four names are
"what the code does", not the datasheet's names.

---

## 4. The transfer sequence

### 4.1 One write — `S 0x68 <reg> <val> P`

`rk29_i2c_xfer` (file `0x2876AC`) plus `rk29_i2c_send_msg` (file
`0x2875E8`):

| # | what | file |
|---|---|---|
| 1 | wait until the status says the bus is **not busy** — before **every** message, not only the first (the second message of a repeated START waits too) | `0x287874`, `0x287844` |
| 2 | clear the event flags (`0x18` = 0) | `0x28789C` |
| 3 | the control `0x24 \|= 0x0C` | `0x2878A8` |
| 4 | the **address byte** into `0x00`: the 7-bit address shifted left, bit 0 = 0 for a write | `0x287810`, `0x287828` |
| 5 | the control `0x24 &= ~0x10` (the STOP bit off) | `0x2878C4` |
| 6 | `0x1C = 5` — the **address phase** | `0x2878E0` |
| 7 | wait for the phase to end | `0x2878E4` |
| 8 | the status must not say "no acknowledge" | `0x2878F4` |
| 9 | the control `0x24 \|= 0x08` (the direction: write) | `0x287604` |
| 10 | for every byte: the byte into `0x00`, `0x24 &= ~0x10`, `0x1C = 4` (the **data phase**), wait | `0x28761C`, `0x287628`, `0x287640` |
| 11 | the status must not say "no acknowledge" (the last byte's is tolerated) | `0x287654`, `0x28766C` |
| 12 | `0x1C = 6` — the **STOP**, then wait until bit 1 of `0x1C` is set | `0x287A80`, `0x287A9C` |
| 13 | clear the event flags and the interrupt enable again | `0x287AB4`, `0x287AC0` |

### 4.2 One read — `S 0x68 <reg> Sr 0x68 <byte> P`

The same, with the address byte's **bit 0 set** (`0xD1` for `0x68`,
files `0x287820`–`0x287828`), the data phase reading the byte out of
`0x04` (`0x287594`), and — on the last byte — the control's **STOP bit
set** (`0x2875B8`).

The **repeated START** is the factory's: the register pointer goes out as
one message and the read follows as the next, and the STOP comes only
after the *last* message of the transfer (`0x287A70`–`0x287A80`). The
STOP bit of the control register is cleared again in step 5 of the second
message (`0x2878C4`), so the second address phase is a repeated START and
not a new transaction.

### 4.3 The address byte

```
ldrh r3, [r6, r7]     ; the 7-bit address          (file 0x287800)
tst  r2, #0x10        ; I2C_M_TEN?                  (file 0x287804)
andne r3, r3, #0x300  ; a 10-bit address           (file 0x28780C)
lsleq r3, r3, #1      ; else << 1                  (file 0x287810)
...
tst  r2, #1           ; I2C_M_RD?                   (file 0x287820)
orrne r3, r3, #1       ; read: bit 0 set            (file 0x287824)
biceq r3, r3, #1      ; write: bit 0 clear         (file 0x287828)
```

So `0x68` goes out as `0xD0` (write) and `0xD1` (read) — `VERIFIED`.

---

## 5. How the driver waits

**The phases are interrupt-driven.** `rk29_wait_event` (file `0x2874BC`)
arms the interrupt enable (`0x14 |= 0x83`, file `0x2874E4`) and sleeps in
`wait_for_completion_interruptible_timeout` (file `0x287510`). The handler
`rk29_i2c_irq` (file `0x287EC4`) masks the interrupts off again (file
`0x287EE0`), reads the event register (file `0x287EF4`), and

* bit 7 set → an error (file `0x287EFC`);
* wait code **1** → bit 0 (file `0x287F24`);
* wait code **2** → bit 1 (file `0x287F34`);

clearing the bit it consumed with a read-modify-write (file `0x287F40`)
and completing (file `0x287F74`).

### 5.1 Which event ends which phase — the wait code is the direction

The wait code is **not** "the address phase" against "the data phase". It is
the **direction** of the phase, and the callers say so:

| who waits | the code | where | the phase |
|---|---|---|---|
| `rk29_i2c_xfer` | **1** | `mov r1, #1` (file `0x2878B4`) | the **address** phase — of a write *and* of a read message |
| `rk29_i2c_send_msg` | **1** | `mov r1, #1` (file `0x287694`) | every **written** byte |
| `rk29_i2c_recv_msg` | **2** | `mov r1, #2` (file `0x2875D0`) | every **read** byte |

So the controller raises **bit 0** when the master *sends* a byte (the
address byte and every written byte) and **bit 1** when the master
*receives* one (the read phase). `VERIFIED` — the chain is the wait code
(`str r1, [r4, #0x15C]`, file `0x2874D8`) read back by the handler
(`ldr r0, [r1, #0x15C]`, file `0x287F0C`) and turned into the bit it tests.

⚠ **A driver that waits for bit 1 after a write waits forever.** Bit 1 is
raised only by a *read*. This kernel waited for it after every written
byte, and the rail therefore never came up: the first byte of the first
write hung the transaction (`E-279`). The host test that should have
caught it raised the same bit for **every** phase — a fake that repeated
the mistake.

The **only** polling the factory does is

* the **bus-idle wait** before a message's address phase — up to 1000 times (file
  `0x287844`), each time reading the status and testing bit 0 (file
  `0x287878`); when the wait runs out the factory **carries on** (file `0x28787C`);
* the **STOP wait** — up to 70 times (file `0x287A7C`), reading `0x1C`
  and testing bit 1 (file `0x287AA0`).

The factory's phase wait is bounded by the **interruptible timeout**: the
100 000 µs at `dev->[0x128]` (file `0x28778C`) — **100 ms**. It is the
*poll* that is unbounded, not the wait.

---

## 6. The clock divider

`rk29_i2c_clockrate` (file `0x287284`):

* the **source clock** is `clk_get_rate(clk_get("i2c"))` (file
  `0x287298`; the probe's `clk_get("i2c")` at file `0x287C28`) — a
  **runtime** value;
* the **target rate** comes from the platform data (offset `0x0C`), copied
  into the device at probe time (file `0x287BFC`); the driver falls back
  to **100 000 Hz** when that field is zero (file `0x287BF8`);
* the **divider field** is **six bits** in the enable register: `0x28`
  bits 5:0, written as `(hi << 3) | lo` (files `0x28732C`, `0x287334`,
  `0x287338`);
* the **search** picks the smallest `hi` with
  `rate / ((5 * target) << (hi + 1)) <= 7` and takes `lo` to be that
  quotient (files `0x2872C8`–`0x2872F4`);
* the **resulting rate** is `rate / (5 * (lo + 1) << (hi + 1))` (files
  `0x28730C`–`0x28731C`);
* when the search runs out, the factory **clamps** to the largest divider
  (`hi = 7`, `lo = 7` → `0x3F`, file `0x287300`).

### 6.1 The board's own numbers

The platform data of every controller carries **`0x61A80` = 400 000** at
offset `0x0C` (files `0x4E5034`, `0x4E5050`, `0x4E506C`, `0x4E5088`) — the
board asks for **400 kHz**, not 100 kHz. The factory's own warning strings
(`<4>%s %s: i2c_rate[%luKhz], scl_rate[%luKhz], real_rate[%luKhz] >
400Khz`, file `0x482A3F`) confirm the 400 kHz ceiling.

The `"i2c"` clock's node has **`pclk_cpu` as its parent** (the node at file
`0x4E3180`, name `i2c0`, parent pointer `0xC08E95F8` = the `pclk_cpu`
node at file `0x4E15F8`), and the live boot log gives `pclk_cpu` as
**37 MHz** (`research/boot/live/factory-boot-20261109.txt` line 31:
`300/135/300/288/300/150/75/37/144/72/36 MHz`).

The node's **own rate is not a constant in the image** — the clock driver
computes it from the GRF fields — so the source clock is a runtime value.
For the record, with 37 MHz:

| target | divider (`hi`, `lo`) | the rate that comes out |
|---|---|---|
| 400 kHz (the board's own) | `hi = 1`, `lo = 4` → `0x0C` | 370 000 Hz |
| 100 kHz | `hi = 3`, `lo = 4` → `0x1C` | 92 500 Hz |

---

## 7. What the driver implements, and where it differs

`crates/platform-rk29/src/i2c.rs` reproduces §4–§6 over a register seam
(`RegisterBus`), with the real hardware behind it in `MmioWindow` (the
crate's `mmio` module, the only place raw pointers are touched). The
controller speaks the crate's existing `touch::I2cHal` seam, so **the VCOM
driver needs no change**: `Tps65185::read_reg` calls
`I2cHal::transfer(addr, &[&[reg]], &mut byte)` and
`Tps65185::write_reg` calls `I2cHal::write(addr, &[reg, value])` — both are
exactly the shapes §4.1 and §4.2 describe.

Deliberate departures from the factory:

1. **the completion is polled, not interrupted** — the same bits the
   factory's handler reads, but without the GIC;
2. **every wait is bounded** — a phase that never ends becomes
   `I2cError::Timeout` instead of a hang (the factory's phase wait is
   unbounded);
3. **the last byte's "no acknowledge" is tolerated**, as the factory does
   (file `0x28766C`) — the constant `TOLERATE_LAST_BYTE_NACK` says so;
4. the Rockchip-specific "write one byte, then read one" combined message
   (flags bit `0x40`, file `0x2879B4`) is **not** implemented — nothing on
   this board uses it;
5. the 10-bit-address path (files `0x287940`–`0x287984`) is **not**
   implemented — nothing on this board uses it.

The host tests are `crates/platform-rk29/tests/i2c.rs`: they drive the
driver against a fake register file that records every access, so the
exact traffic of a write and of a read can be read out of the log.

---

## 8. What stays unknown, and the one measurement that would settle it

| # | unknown | the single measurement that settles it |
|---|---|---|
| 1 | the **names** of the registers (`0x14`, `0x18`, `0x1C`, `0x20`, `0x24`, `0x28`) and what bits 5:0 of `0x28` are called | the Rockchip RK29 I²C controller's datasheet / TRM (the *behaviour* is already verified from the code) |
| 2 | the **source clock rate** of the `"i2c"` node (the parent is `pclk_cpu` = 37 MHz, but the node may divide it) | read `clk_get_rate(clk_get("i2c"))` once on the board (one `printk` in a scratch probe), or scope the SCL line and count the period |
| 3 | what the `0x1A` field of the clock node (file `0x4E3180`, offset `+0x44`) means — a divider, a rate or a flag — and whether the node divides `pclk_cpu` at all | the Rockchip clock driver's node layout, or the same clock-rate read |
| 4 | what the factory's `udelay` between the bytes (`dev->[0x16C]`) is on this board — it is `0` unless the message carries the Rockchip flag `0x20` (file `0x2877F0`) | the flag is not set by any driver in the image ⇒ the delay is **0**; `INFERRED` |
| 5 | the meaning of the command register's value `0` (written twice at init, files `0x2873F8`/`0x287400`) | the TRM; the driver never reads it back |
| 6 | whether the "no acknowledge" tolerance on the last byte (file `0x28766C`) is a deliberate factory quirk or a latent bug | one scope capture of an I²C write whose last byte is refused — or one deliberate NACK from a client |

---

## 9. Reproducing this

```bash
# the kernel, the symbol table and the disassembler the notes use
python3 tools/kernel-recover/recover_factory_kernel.py \
    research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img /tmp/texet-work
python3 tools/kernel-recover/disasm.py c068fb80 0x288   # rk29_i2c_probe
python3 tools/kernel-recover/disasm.py c068f3ac 0x70    # rk29_i2c_init_hw
python3 tools/kernel-recover/disasm.py c068f284 0x128   # rk29_i2c_clockrate
python3 tools/kernel-recover/disasm.py c068f6ac 0x4d4   # rk29_i2c_xfer
python3 tools/kernel-recover/disasm.py c068f5e8 0xc4    # rk29_i2c_send_msg
python3 tools/kernel-recover/disasm.py c068f544 0xa4    # rk29_i2c_recv_msg
python3 tools/kernel-recover/disasm.py c068f4bc 0x88    # rk29_wait_event
python3 tools/kernel-recover/disasm.py c068fec4 0xe4    # rk29_i2c_irq
```

Cross-refs: `E-043b`, `E-047`, `E-112`, `E-169`, `E-171`, `E-174`,
`E-181`, `E-184`, `E-240`, `E-241`, `Q-003`, `Q-007`, `C-6`.
