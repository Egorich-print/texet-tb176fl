# The VCOM rail's I²C path: the factory's, ours, and the one line that is missing

Status: **research-grade, evidence-backed**. Nothing was flashed; the board was
not touched. The source is the recovered factory kernel
(`research/device/rkflashtool/kernel-from-device.bin`, sha256 `8d4c01a8…`),
read with `tools/kernel-recover/disasm.py`; every offset below is a
**kernel-file offset** and every virtual address is `offset + 0xC0408000`
(`research/kernel/BOARD-CONFIG.md` §1).

Confidence labels follow `research/EVIDENCE-INDEX.md`.

---

## §0 The question, and the answer in one paragraph

On 2026-11-11 the VCOM probe image (#10b) failed to bring the rail up. The
console said (`vcom hold`, `/tmp/tb176/live-console.log`):

```
vcom: FAILED: the rail did not come up: Bus(Timeout)
vcom: en=0x61 b6run d=divider
vcom: st=0x01 b0busy b1nack
vcom: ev=0x00 b0tx b1rx b7err
vcom: ctrl=0x0c b2on b3dir b4stop
```

Read carefully, that says something quite specific: the controller **did** start
the address phase (`ctrl` = 0x0C — the controller is on and driving), the bus
says **busy**, there is **no** event and **no** NACK, and the transfer never
ends. A chip that is *there* and refuses would say **NACK**; a bus whose clock
never rises says exactly this. ⇒ **the chip is not answering, and it is not
answering because it is not in a state to answer.**

This note walks the factory's own path — the *only* path on this board that is
known to work, because the factory's kernel found the chip on the first try
(`papyrus: detected device with ID=65 (TPS65185r1p2)`) — and compares it with
ours, step by step.

**⇒ The answer: our I²C driver is equivalent to the factory's, instruction for
instruction. What was missing was one line of the *board's* state: the
factory's boot **powers the panel's rail** (GPIO 186 low) before the chip is
talked to, and our probe never did.**

---

## §1 What the factory does, in order, with the file offsets

| # | what | where | label |
|---|---|---|---|
| 1 | `rk29_gpio_init`: the GPIO banks | `0x4E46BC` (the chip table) | VERIFIED |
| 2 | `rk29_backlight_io_init`: GPIO **186** → **low** (`gpio_direction_output(186, 0)` + `__gpio_set_value(186, 0)`) | `0x40478`–`0x404A8` | VERIFIED |
| 3 | `rk29_fb_io_init`: GPIO **152** → **low** | `0x4029C`–`0x402D4` | VERIFIED |
| 4 | `ebc_io_init`: `GRF[0xC0] \|= 0x00C00000` | `0x40064`–`0x40078` | VERIFIED |
| 5 | `rk29_i2c_probe`: reset (17 ms) → divider → run bit; the pads muxed by `rk29_i2c1_io_init` | `0x287B80`, `0x2873AC`, `0x40518` | VERIFIED |
| 6 | `papyrus_probe`: GPIO 217 low → 110 ms → high; GPIO 209 high; 50 ms; **read register `0x10`** (REVID) | `0x1A4130`–`0x1A41C0` | VERIFIED |
| 7 | `papyrus_hw_setreg(dev, 1, 0)` — ENABLE = 0 | `0x1A41F8` | VERIFIED |
| 8 | EBC ready → first prepared frame → `papyrus_hw_power_req(priv, 1)` — ENABLE `0x20` → `0xAF` from zero cache. The alternative I²C probe also passes 1 on success; binding not established. `0x6F` → `0x4F` belongs to OFF only. | `0x19D244`, `0x1A46C8`, `0x1A4570`–`0x1A463C`, `0x1A4734` | STATIC (2026-12-18) |

**And the factory's own boot log puts them in that order:**

| when | what | where |
|---|---|---|
| 0.563 s | `RK29 Backlight Driver Initialized..` — **GPIO 186 low** | `research/boot/live/factory-boot-20261109.txt:101` |
| 0.895 s | `rk29_ebc io mux set ok!` — **GRF[0xC0]** | same file, line 124 |
| **1.105 s** | **`papyrus: detected device with ID=65 (TPS65185r1p2)`** | same file, line 125 |
| 3.810 s | the touch controller on `i2c-2` (`2-0071`) | same file, line 183 |
| 3.839 s | the RTC on `i2c-0` (`0-0051`) | same file, line 187 |

⇒ **the chip answered 0.54 s after the panel's power line went low.**

---

## §2 Our path, compared step by step

The comparison is not "the two look similar" — it is instruction against
instruction, from the factory's own disassembly.

| what | the factory | ours | verdict |
|---|---|---|---|
| controller base | `i2c-1` = `0x2005_4000` (resource table `0x4DF0DC`) | the same | ✅ |
| clock gate | `gate_mode`: register `0x5C + (id>>5)*4`, bit `id & 0x1F`, **cleared to enable**; the `"i2c1"` node's id is **`0x4C`** (node at file `0x4E31D8`, id at `+0x3C`) ⇒ **CRU `+0x64`, bit 12** | `CRU + 0x64`, bit 12, cleared — and the gate is **read back** | ✅ |
| divider | `rk29_i2c_clockrate`: the field is **`exp \| (rem << 3)`**, exp in bits 2:0 — so `0x21` is exp 1 / rem 4 = **360 kHz** at 36 MHz | `0x21` | ✅ |
| reset | held ~17 ms, then released | 17 ms | ✅ |
| pads' mux | `rk29_mux_api_set("gpio1a7_i2c1scl_name", 1)` / `…sda…` ⇒ `GRF[0x50]`, **shift 14 / 12**, mask `0x2` ⇒ `0x5000` | `GRF[0x50] = 0x5000` | ✅ |
| the chip's address | the global at `0xC0903F38` holds **`0x68`**; the address byte goes out as `0xD0`/`0xD1` | `0x68`, `(addr<<1)|rd` | ✅ |
| the bus | adapter **1** (`i2c_get_adapter(1)`, `0x1A4198`) — and the factory's probe **succeeded**, so the chip is on adapter 1 | adapter 1 | ✅ |
| the chip's power edge | GPIO 217 low → `msleep(110)` → high; GPIO 209 high; `msleep(50)` | the same | ✅ |
| the chip's id | register **`0x10`** (`papyrus_hw_get_revid`, `0x1A4094`) | `REG_REVID` | ✅ |
| the transaction | one write message (the register number) + one read message, **one** `i2c_transfer` (repeated START), STOP at the end | the same shape | ✅ |
| the address phase | events ← 0; `ctrl \|= 0x0C`; the address byte → `0x00`; `ctrl &= ~0x10`; `0x1C = 5`; wait for the **TX** event (code 1) | the same | ✅ |
| the data phase | `ctrl \|= 0x08`; the byte → `0x00`; `ctrl &= ~0x10`; `0x1C = 4`; wait for the TX event; the NACK check with the last-byte tolerance | the same | ✅ |
| the wait | `rk29_wait_event` arms `0x14 \|= 0x83` **after** the command is written, and the handler masks it off again | the same | ✅ |
| GPIO registers | `DR` at `+0x00`, `DDR` at `+0x04` (`rk29_gpiolib_direction_output`, `0x1E13C0`), and the direction is set **before** the data | the same | ✅ |

⇒ **There is no difference in the I²C path.** Every register, every order, every
value matches. The failure is therefore **not** in the driver.

---

## §3 The one line that was missing

`bring_up()` — the factory's EBC bring-up (clock gate, bus mux, the panel's
power pins) — was called from **one** place only: the *panel* path
(`firmware/kernel/src/panel_hw.rs`). **The VCOM probe never called it.** So the
probe asked the chip for its id on a board where, in the factory's boot:

* the panel's power line (GPIO 186) was **low** — the factory's
  `rk29_backlight_io_init` had driven it low at 0.563 s;
* the CABC enable (GPIO 152) was **low** — `rk29_fb_io_init`;
* `GRF[0xC0]` carried the EBC's bus mux — `ebc_io_init` at 0.895 s.

⇒ **the probe asked a TPS65185 that was not in the state the factory's chip was
in.** A PMIC whose supply is not up does not answer: the controller starts the
address phase, SCL never rises, the phase never ends — `status` = busy, **no**
events, **no** NACK, and the driver's bounded wait reports a timeout. That is
the console, line for line.

**⇒ the fix is one step:** the probe establishes the factory's *boot* state
before it talks to the chip
(`texet_platform_rk29::bringup::boot_state_ops`). It is the **power** state,
not a frame: no EBC register is written, no waveform is staged, the glass is
not excited. (The EBC's own clock gate is deliberately left closed — nothing
the TPS65185 does depends on it, and the probe does not touch the EBC.)

---

## §4 Two side findings, one of them a bug of ours

### 4.1 The pull's polarity was inverted in our code

The factory's `rk29_gpiolib_PullUpDown(chip, offset, set)` (file `0x1E4510`)
branches on its third argument:

```
cmp r2, #0
orreq r1, r0, r4, lsl r1     ; set == 0  →  SET the bit
bicne r1, r0, r4, lsl r1     ; set != 0  →  CLEAR the bit
```

The argument is the caller's request, passed straight through by
`gpio_pull_updown` (file `0x1E26C`), and the factory's own touch driver asks
for a **pull-up** with the value **1** (`gpio_pull_updown(2, 1)`, file
`0x27EBE4`).

⇒ **a pull-up CLEARS the bit; a pull-down SETS it.** Our
`iomux::set_pull_up(up = true)` did the opposite — it *set* the bit, i.e. it
asked for a pull-**down**, and a pull-down on SCL is a bus whose clock can never
rise.

On this board the write was a **no-op** (the reset value of port 1's pull
register is `0xE0` — bits 6 and 7 already set — measured by the probe), so it
never broke anything; but a no-op with the wrong polarity is one reset away
from breaking the bus. **The function now mirrors the factory's mechanism, and
the probe does not write the register at all** — the factory does not write it
for these pads, and the board's own external pull-ups are what hold the bus
high (`E-309`).

### 4.2 The factory never touches the I²C pads' pull register

The address is computed at run time (`GRF + (port + 30) * 4`, so port 1's is at
`GRF + 0x7C` — the factory's own gpio-chip table, file `0x4E46BC`, confirms the
per-port bases), so a static scan cannot see it. The only writer is
`gpio_pull_updown`, and the factory has exactly **three** call sites:

| call site | the GPIO | when |
|---|---|---|
| `inferpoint_ts_probe` (`0x27EBE4`) | GPIO 2 (the touch's line) | 3.8 s |
| `rk29_adc_battery_probe` (`0x28AF0C`, `0x28AF4C`, `0x28AF8C`) | the battery's lines — GPIO 130/131, **port 4** | 0.22 s |
| `keys_probe` (`0x39CD58`) | the keys' line | boot |

**None of them is an I²C pad.** ⇒ the pads' pull is whatever the reset left
(`0xE0`), in the factory as in our probe, and the factory's I²C works with it.

---

## §5 What stays open

1. **Is the panel's power line what powers the TPS65185?** The chain above is
   a *difference*, and the only difference found; whether it is the *cause* is
   the next experiment (the probe with the boot state, one visit). The
   alternative candidate is the **ACT8931**, the main PMIC: the factory's
   driver probed it at 0.246 s and programmed it at 0.306 s
   (`1224 act8931_set_init`), and our kernel never touches it. The factory's
   `act8931_set_init` (file `0x400688`) enables exactly three regulators by
   name — **`act_ldo1`, `act_ldo2`, `act_ldo3`** — and the boot log shows the
   PMIC registering seven: `ACT_LDO1..4` and `ACT_DCDC1..3`, each
   programmable 600 mV … 3.9 V. **Which of them feeds the TPS65185 is
   `UNKNOWN`** (`research/hardware/POWER-TREE.md`), and the board's rail
   topology is the open question behind it.
2. **What the pull bit means electrically.** If "set" means pull-down, then
   `0xE0` holds the I²C pads down at reset and the **board** must carry
   external pull-ups — which is the normal way an I²C bus is built, and is
   consistent with the factory's working I²C. Either way the consequence for
   this project is the same: **leave the pads' pull as the factory leaves it.**
3. **The adapter numbering.** The board's I²C client table says the TPS65185
   is on "bus 2", while the factory's driver asks for adapter **1** — and the
   factory's probe *succeeded*, so the chip is on adapter 1. The live boot log
   shows the touch on `i2c-2` and the RTC on `i2c-0`, so the board table's bus
   field is **not** the adapter number
   (`research/kernel/BOARD-CONFIG.md` §2, `EXPECTED_I2C` in
   `tools/kernel-recover/recover_board_config.py`). Two clients marked "bus 1"
   live on adapters 0 and 2 — so that field carries no adapter information at
   all, and the ACT8931's own adapter (its probe takes the client the board
   handed it, never `i2c_get_adapter`) is **unknown** for the same reason.
4. **The chip's own sequencing registers.** The factory programs the TPS65185's
   UPSEQ0/1 and DWNSEQ0/1 (`0xE1`, `0x55`, `0x1B`, `0xC0`) into the chip's
   cached bytes; our probe does not write them, because it only measures the
   rail and never powers the panel's high-voltage rails down in an order. If
   the next visit shows the chip answering but the rails not coming up, these
   are the next thing.

---

## §6 Reproducing this

```bash
# the factory's own code, step by step
python3 tools/kernel-recover/disasm.py c0448460 0x60   # rk29_backlight_io_init (GPIO 186 low)
python3 tools/kernel-recover/disasm.py c0448298 0x50   # rk29_fb_io_init      (GPIO 152 low)
python3 tools/kernel-recover/disasm.py c0448064 0x30   # ebc_io_init          (GRF[0xC0])
python3 tools/kernel-recover/disasm.py c05ac130 0x1c0  # papyrus_probe        (the chip's power edge)
python3 tools/kernel-recover/disasm.py c05abfb8 0x90   # papyrus_hw_getreg    (the transaction's shape)
python3 tools/kernel-recover/disasm.py c068f3ac 0x70   # rk29_i2c_init_hw
python3 tools/kernel-recover/disasm.py c068f7e0 0x180  # rk29_i2c_xfer        (the address phase)
python3 tools/kernel-recover/disasm.py c068f5e8 0xc4   # rk29_i2c_send_msg    (the data phase)
python3 tools/kernel-recover/disasm.py c043c930 0xc0   # gate_mode            (the clock gate)
python3 tools/kernel-recover/disasm.py c0441510 0x70   # rk29_gpiolib_PullUpDown (the pull's polarity)
```

Cross-refs: `E-291`, `E-278`, `E-279`, `E-252`, `E-304`, `E-309`;
`research/unknown-aspects-wave2/I2C-CONTROLLER.md`;
`research/unknown-aspects/TPS65185-POWER-CHAIN.md`;
`research/eink/wave3/EBC-BRINGUP.md`; `docs/KNOWN-LIMITATIONS.md` §3.
