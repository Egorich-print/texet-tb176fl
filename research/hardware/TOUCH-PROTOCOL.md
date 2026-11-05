# The touch controller's protocol — CYTOPS, as the factory driver speaks it (2026-11-05)

**Question.** `Q-006`: the touch controller. The family was known
(`E-170`: a Cypress/Infinite **InTouch (CYTOPS)** part, the only touch driver
the factory kernel ships), but not the **protocol** — how to talk to it — and
not the part number.

**Answer.** The protocol is now read out of the factory kernel, which ships
the **whole driver**. It is tiny:

```text
READ  (report):   S addr 0x00 P   S addr <13 bytes> P
WRITE (standby):  S addr 0x00 0x02 P
RESUME:           no I²C at all — a GPIO pulse only
```

Two separate transfers — the page pointer is written first, then the data is
read — not one repeated-start read. No CRC, no length byte, no checksum.

**Status: the protocol is read.** The **part number is not**: the driver
never asks the controller what it is (§3).

---

## 1. Where the driver is

| symbol | VA | file |
|---|---|---|
| `inferpoint_ts_probe` | `0xC041AA98` | `0x27EB4C` |
| `inferpoint_ts_work` | `0xC041AB0C`… | `0x27F0AC` |
| `inferpoint_ts_isr` | — | `0x27F074` |
| `inferpoint_i2c_recv` / `_txdata` | — | `0x27F01C` / `0x27F134` |

The i2c-driver object at VA `0xC0910F08` (file `0x508F08`) carries
`probe@+0x0C`, `remove@+0x10` and the name `"cytts_touch"` at `+0x24` (file
`0x481C4F`) — and nothing else. The driver binds to the address the board's
client table gives it, `0x71`, with no negotiation.

The ground truth for the I²C message layout is the kernel's **own** transfer
routine (file `0x287FF0`–`0x288064`): `struct i2c_msg` is
`addr@+0`, `flags@+2`, `len@+4`, `buf@+8`, with a **24-byte** stride.

## 2. The transfers

| direction | bytes | file |
|---|---|---|
| write the page pointer | `00` | `0x27F0E8` (the value), `0x27F128` (the length) |
| read the page | 13 bytes, `I2C_M_RD` | `0x27F10C`–`0x27F120` |
| write standby | `00 02` | `0x27EFD4`–`0x27EFD8` |

The address is never hard-coded: a u16 at `client+0x02` (file `0x27F0EC`,
`0x27EFF0`) becomes `msg->addr`.

**Only one register/page is used: `0x00`** — as a pointer to the touch-data
page and as the target of the standby value. No other register number appears
anywhere in the driver.

## 3. The part number is *not* in the firmware

The CYTOPS drivers of other platforms probe the controller for a chip id and
match it against a table. **This driver does not**: `inferpoint_ts_probe`
(file `0x27EB4C`–`0x27EE6C`) contains **zero** I²C calls, and the whole
driver has exactly **two** `i2c_transfer` calls (file `0x27F134` and
`0x27F01C`). There is no id table in the image to find.

So the *family* is a fact (the driver's own name and its `inferpoint_*`
symbols), the *protocol* is a fact, and the **part number is not recorded
anywhere in the firmware** — it can only come from the chip itself.

## 4. The report page

Thirteen bytes, read into the driver's stack buffer. As the driver reads
them:

| byte | used? | meaning |
|---|---|---|
| 0, 1 | no | header — ignored |
| 2 | **yes** | status: bits 0-3 count the fingers, bit 1 says "second finger" |
| 3-4 | **yes** | finger 0 **Y**, little-endian |
| 5-6 | **yes** | finger 0 **X**, little-endian |
| 7-8 | no | finger 0's trailing bytes — ignored (the pressure slot) |
| 9-10 | **yes** | finger 1 **Y**, little-endian |
| 11-12 | **yes** | finger 1 **X**, little-endian |

The two records are six bytes apart, `[Y:2][X:2][?:2]` each; the second
record's trailing two bytes fall outside the 13-byte page.

**No pressure and no area are reported.** The driver never reads bytes 0, 1, 7
or 8, and it emits `ABS_PRESSURE` only as a hard zero on release. Its own
report struct holds just X, Y, X2, Y2.

### The events it emits

| event | code | when |
|---|---|---|
| `EV_ABS` `ABS_MT_POSITION_X` | `0x35` | finger 0 X, then finger 1 X |
| `EV_ABS` `ABS_MT_POSITION_Y` | `0x36` | finger 0 Y, then finger 1 Y |
| `EV_KEY` `BTN_TOUCH` | `0x14A` | 1 on touch, 0 on release |
| `EV_KEY` | `0x102` | 1 for the second finger, 0 on release |
| `EV_ABS` `ABS_PRESSURE` | `0x18` | 0 on release |
| `EV_SYN` `SYN_MT_REPORT` | `2` | after each finger |
| `EV_SYN` `SYN_REPORT` | `0` | end of frame |

Two quirks worth **not** copying: the driver emits the MT codes but **never**
emits `ABS_MT_SLOT`, and its release path ends with two `EV_KEY` events where
`SYN_REPORT` was meant.

## 5. The coordinates — and the rotation

```
X = (800 * X_raw) >> 11        X_raw = buf[5] | buf[6] << 8
Y = (600 * Y_raw) >> 11        Y_raw = buf[3] | buf[4] << 8
```

The raw value is 11 bits wide, and the panel size is a **hard-coded constant
pair** — `0x320` (800) for X and `0x258` (600) for Y — not something read
from the controller.

> **The controller thinks the screen is 800 wide; the panel is 600 wide.**
> The controller is mounted a quarter turn from the panel, so its X axis runs
> along the panel's **height** and its Y axis along the panel's **width**.
> The factory driver hands the raw coordinates to the input layer unchanged
> and lets the reader rotate them — which is why the panel is portrait
> 600 × 800 (`E-043b`) while the touch space is landscape 800 × 600.

Which way the rotation goes cannot be settled from the bytes: it is a
property of how the controller is glued to the screen. Our model
(`crates/platform-rk29/src/touch.rs`) therefore states the rotation
explicitly — `TouchRotation::Clockwise` or `CounterClockwise` — and marks the
choice `UNKNOWN` until the device is in hand.

## 6. The interrupt path

```
GPIO 205 (reset)  ──┐
GPIO 2   (IRQ)    ──┴─► IRQ 102  ─► request_threaded_irq(inferpoint_ts_isr)
                                              │
                                              ├─ sets the flag byte at 0xC0950468
                                              └─ schedule_work(&ts->work)
                                                        └─ inferpoint_ts_work
```

The GPIO numbers are **hardcoded in the driver** (the platform data is
empty): reset `205` (file `0x27EB9C`), IRQ `2` (`0x27EBD4`), and the Linux
interrupt number `102` stored at `0x27ED78`/`0x27ED80` — the kernel's GPIO
map adds 100 to the GPIO number on this board.

**Resume** does no I²C at all: it pulses the reset line and leaves the
controller to be re-read.

## 7. What the bytes do not decide

* **The part number** (§3).
* **The rotation's direction** (§5).
* The four bytes the driver ignores — bytes 0, 1, 7 and 8 — most likely the
  pressure and area fields, but the driver does not say.
* The controller's real register map: only page `0x00` is ever touched.

## 8. In the code

`crates/platform-rk29/src/touch.rs` — the protocol as code: the two
transfers, the report parser, the scaling, the rotation, the event codes and
the I²C seam (`I2cHal`), with tests that check the parsing, the scaling, the
rotation's bounds and the exact byte sequence of the two transfers.
