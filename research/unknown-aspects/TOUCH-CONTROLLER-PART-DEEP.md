# Touch controller part identification — deep pass

**Question:** `Q-006` (part number) and the rotation sense of the touch
space.  
**Method:** static analysis of the factory kernel recovered from
`teXet_TB-176FL_firmware_v1.0_1403679383.rar`, plus the teardown photographs
and the existing protocol report. No device access, no destructive operation.  
**Status at close of this pass:** the *family*, *address*, *bus* and *protocol*
are settled (`E-169`, `E-170`, `E-177`); the *part number* and the *rotation
sense* remain `UNKNOWN`. This file records **where the evidence is zero**, not
just that it is missing.

---

## 1. Where the driver actually is

Factory kernel (`research/kernel/FACTORY-KERNEL-RECOVERY.md`,
SHA-256 `8d4c01a8…74b5c`, VA base `0xC0408000`):

| symbol | VA | size-ish | what it is |
|---|---|---|---|
| `inferpoint_ts_init` | `0xC041AA98` (initcall `0xC0424A60`) | — | module init, registers the i2c driver |
| `inferpoint_ts_probe` | `0xC0686B4C` | `0x2E8` | binds the device, sets up input, GPIOs, IRQ |
| `inferpoint_ts_isr` | `0xC0687074` | `0x38` | sets the flag, schedules work |
| `inferpoint_ts_work` | `0xC06870AC` | `~0x2FC` | performs the transfer, parses, emits events |
| `cytts_touch_earlysuspend` / `_earlyresume` | `0xC0686F50` / `0xC0686E6C` | — | early suspend / resume (input sync) |
| `inferpoint_ts_id` | `0xC07E8734` | `0x18` | **the string `"cytts_touch"`** (and three zero words) |

The I²C client is the board's own table entry `cytts_touch` at `0x71` on
bus 1 (`E-169`). The driver's `i2c_driver` binds by name only; there is **no
`id_table` matching beyond the name** (§3 of
`research/hardware/TOUCH-PROTOCOL.md`).

---

## 2. Strings actually present

`strings kernel_0.Image | grep -i …` over the recovered image:

Present (relevant):

- `cytts_touch`
- `cyttsp_touch_i2c_hw_reset`
- `cytts_touch_ts_resume` / `cytts_touch_ts_suspend`
- `inferpoint_i2c_txdata` / `inferpoint_i2c_recv`
- `cyttsp_init_platform_hw TPS_GPIO_RESET gpio_request error`
- `cyttsp_init_platform_hw TPS_GPIO_IRQ gpio_request error`
- `shy Cytts  %s..`
- `shy Cytts   %s. idle return...`
- `--------inferpoint_ts_work-------%d---.`
- `shy  inferpoint_ts_init`
- `<3>%s %s: Unable to request touchscreen IRQ.`

Absent (searched, zero hits):

- any `CY8C…` / `TMA…` / chip-number string
- any firmware-revision / bootloader-version string
- any `CY_REG_*` / register-name string
- any "true touch" / "Cypress" marketing string in the driver's own text
- any `inferpoint` part-family string beyond the symbol name
- any I²C register dump / debug print keyed to a chip id

**Result: the *strings* channel contributes the family signal (`cytts_touch` +
`cyttsp_*` + `inferpoint_*`) and nothing attributable.** The names
`cyttsp_touch_i2c_hw_reset` and `TPS_GPIO_*` are the OEM's own renamed
wrappers; they do not contain a part number.

A web/patent lookup turns up **Inferpoint Systems (Shenzhen) Ltd.** as a touch
company (patent US 2012/0162134 on eliminating display influence on touch).
That matches the symbol prefix `inferpoint_ts_*`. It does **not** give a part
number, and the kernel image contains no Inferpoint product name.

---

## 3. Call graph read

### 3.1 `inferpoint_ts_probe` (`0xC0686B4C`)

Call sites observed in disassembly:

- `gpio_request(0xcd /* 205 */, …)` — reset line, then on failure
  `gpio_request(2, …)` — IRQ line
- `gpio_pull_updown(2, 1)`, `gpio_direction_input(2)`,
  `gpio_direction_output(205, 1)`
- sleeps `msleep(100)` / `msleep(500)` around reset
- `input_allocate_device`, `dev_set_drvdata`
- writes the **geometry constants** into the input device:
  `0x320` (800) at `input+0x33C`, `0x258` (600) at `input+0x340`
- `input_register_device`
- `request_threaded_irq(irq=102, handler=inferpoint_ts_isr, thread=inferpoint_ts_work)`
- `register_early_suspend(...)`

**No I²C call appears anywhere in `probe`.** There is no probe handshake, no
chip-id read, no sysinfo read. This matches the protocol report (§3): the part
number is not discoverable at probe time from the bytes we have.

### 3.2 `inferpoint_ts_isr` (`0xC0687074`)

- stores `1` into the flag byte at `0xC0950468`
- `disable_irq_nosync`
- `schedule_delayed_work(..., 0)` (queued work at `ts+0x14`)

No I²C. No GPIO beyond the IRQ.

### 3.3 `inferpoint_ts_work` (`0xC06870AC`)

The whole touch path. Its I²C sequence (quoted for attribution):

1. builds a `struct i2c_msg[2]`, stride 24 bytes:
   - message 0: `addr = client+0x02` (= `0x71`), `flags = 0` (write), `len = 1`,
     `buf → [0x00]` (the page pointer)
   - message 1: `addr = 0x71`, `flags = 1` (I²C_M_RD), `len = 0x0D` (13),
     `buf → stack[0x30..0x3D]`
2. single `i2c_transfer(adapter, msg, 2)` — **repeated START**, no STOP between
3. on error prints `inferpoint_ts_work` and returns
4. `status = buf[0x32] & 0x0F`; if zero, releases
5. otherwise decodes:
   - finger 0: Y = `buf[0x33]|buf[0x34]<<8`, X = `buf[0x35]|buf[0x36]<<8`,
     then scales `Y' = (600*Y)>>11`, `X' = (800*X)>>11`
   - finger 1 (if `status & 2`): same from `buf[0x39..0x3C]`
6. emits `ABS_MT_POSITION_X/Y` (0x35/0x36), `BTN_TOUCH` (0x14A),
   `BTN` 0x102 for the second finger, `ABS_PRESSURE` (0x18), `SYN_MT_REPORT` (2),
   `SYN_REPORT` (0)
7. release path: emits `ABS_PRESSURE = 0`, `BTN_TOUCH = 0`, `BTN = 0`,
   then `EV_KEY(0,0)` (driver quirk)

Nothing in `work` reads a second register or a chip id. The trailing four bytes
of the 13-byte page (`buf[0..1]`, `buf[0x37..0x38]`) are **never read**.

### 3.4 Standby

`cytts_touch_earlysuspend` calls the work path's i2c write helper with
`[0x00, 0x02]` — a separate transaction, no read. Resume does no I²C at all:
it just pulses reset (`0xCD` / GPIO 205) the way `probe` does.

---

## 4. I²C register reads — total inventory

For attribution specifically: **one register address is ever used, `0x00` (the
page selector), and only as a pointer / standby target.** There is no register
map exercised beyond it, and no chip-id, version, sysinfo, capability, sensor
geometry or scan register is read.

| kind of read | present? | evidence |
|---|---|---|
| chip / device id read | **no** | zero `i2c_transfer` in `probe`; single msg0 byte `0x00` in `work` |
| firmware / bootloader version read | **no** | no `CY_REG_*` or version byte parsed |
| sensor-size / resolution read | **no** | `800` / `600` are hard-coded constants (§5), not read back |
| multi-page / register-select read | **no** | only `0x00` appears |
| repeated-start report read | **yes** | the 13-byte `0x00` page, repeated start, no CRC |
| standby write | **yes** | `[0x00, 0x02]` |
| resume I²C | **no** | GPIO pulse only |

**Bottom line:** the I²C-read channel yields **zero** attribution evidence.
The controller is never asked what it is, on any code path in this kernel.

---

## 5. CYTOPS protocol and raw coordinate ranges

(Already in `research/hardware/TOUCH-PROTOCOL.md` and code in
`crates/platform-rk29/src/touch.rs`; reproduced here for completeness.)

### 5.1 Wire protocol

```
READ (report):   S addr 0x00 (no STOP) Sr addr <13 bytes> P   — repeated START
WRITE (standby): S addr 0x00 0x02 P
RESUME:          GPIO pulse only (reset, no I²C)
```

- I²C address: `0x71` (7-bit), bus 1 (`E-169`).
- No CRC, no length byte, no checksum.
- 13-byte page, register/page selector `0x00` only.

### 5.2 Report page

| byte | used? | meaning |
|---|---|---|
| 0, 1 | no | header — ignored by the driver |
| 2 | **yes** | status: bits 0–3 = finger count; bit 1 = second finger present |
| 3–4 | **yes** | finger 0 **Y**, little-endian |
| 5–6 | **yes** | finger 0 **X**, little-endian |
| 7–8 | no | trailing / pressure slot — **ignored** |
| 9–10 | **yes** | finger 1 **Y**, little-endian |
| 11–12 | **yes** | finger 1 **X**, little-endian |

Records are 6 bytes apart: `[Y:2][X:2][?:2]`. No pressure and no area are
reported (`ABS_PRESSURE` is only ever emitted as `0` on release).

### 5.3 Scaling and raw ranges

```
X_ctrl = (800 * X_raw) >> 11       (X_raw is 11 bits, 0..2047)
Y_ctrl = (600 * Y_raw) >> 11       (Y_raw is 11 bits, 0..2047)
```

- Controller coordinate space: **800 (width) × 600 (height)**, landscape.
- Panel coordinate space: **600 (width) × 800 (height)**, portrait
  (`PanelGeometry::TB176FL`, `research/eink/EBC-FACTORY-DRIVER.md`).
- Top of range: `raw = 2047 → X = 799, Y = 599` (asserted by tests in
  `touch.rs`). Raw inputs at `0` map to `0`.

So the **controller believes the screen is 800 wide**, while the panel is 600
wide. A quarter-turn mounting is a structural fact (§6); the sense of that
turn is not.

---

## 6. Rotation sense — verification attempt

### 6.1 What the firmware implies

The kernel hands `{X_ctrl, Y_ctrl}` straight to the input layer; it never
rotates. The two spaces are 90° apart, so the host must rotate. The two
candidate mappings already in code (`crates/platform-rk29/src/touch.rs`,
`TouchPoint::to_panel`):

```
Clockwise:        (panel_x, panel_y) = (Y_ctrl, 799 - X_ctrl)
CounterClockwise: (panel_x, panel_y) = (599 - Y_ctrl, X_ctrl)
```

Both land inside the 600×800 panel (asserted by tests) — geometry does not
discriminate.

### 6.2 Hardware clues examined

1. **Teardown FPC photo** (`research/device/teardown/markings/board-touch-fpc.jpg`,
   E-094): flex marked `-01A-V2`, COG marking **illegible** in the cited crop.
   An additional automated image description pass over that same crop could not
   resolve any part number, silkscreen index or pin-1 dot; high-gloss COG die
   and lighting hide the laser mark. The FPC's physical orientation in the
   housing (entry side, cable route) could in principle reveal which edge of
   the touch sensor is "top" relative to the panel, but no axis marking or
   consistent orientation reference (e.g. the LCD's panel notch) is visible in
   the available photographs to anchor it. **Result: no usable clue.**
2. **Board geometry / pin clues:** the GPIO/pin references in the firmware
   (`reset 205`, `IRQ 2` → `102`) say which pins toggle, not how the sensor is
   rotated. The board's reset/IRQ lines carry no orientation. **Zero evidence.**
3. **Strings / call-graph / I²C reads:** none mention orientation or axis.
   **Zero evidence.**
4. **Panel geometry / E-Ink clues:** the EBC panel is 600×800 portrait with a
   known DSP window, but that is independent of the touch sensor's mounting.
   **Zero evidence.**

### 6.3 Outcome

**There is currently zero evidence for either rotation sense.** The choice in
`TouchRotation` stays `UNKNOWN`-tagged until a device is in hand. The natural
verification on the device is: emit one known touch at a known panel corner
and observe which mapping (of the two above) reproduces it; both produce
in-bounds points, so the disambiguation needs a ground-truth point, not
range checking.

---

## 7. Candidate parts (not attributable)

No part number is recoverable from firmware, strings, call graph or I²C reads.
What follows is **candidate narrowing from the family signal only**, and every
row must be read as *unconfirmed*.

| candidate | basis | compatible with observed protocol? | confidence |
|---|---|---|---|
| **CY8CTST341** (Cypress TrueTouch Gen3 TST) | listed in the stock `cyttsp_core` driver as a part using the same data struct / "operational mode" family; multi-touch, 11-bit X/Y report | plausible — the kernel's 13-byte report is a subset of the Gen3 `xy_data` shape | `INFERRED (family only)` |
| **CY8CTMA340** (Cypress TrueTouch Gen3 TMA) | same stock driver; same family | plausible | `INFERRED (family only)` |
| **CY8CTST241 / CY8CTMA240** (Gen2-era equivalents in the same Txx3xx line) | same family prefix | plausible but older; same protocol class | `INFERRED (family only)` |
| **OEM-peripheralised / Inferpoint-labelled CYTTSP variant** | symbol prefix `inferpoint_ts_*` + the Inferpoint patent record | possible — the kernel is an OEM-modified derivative, not mainline `cyttsp` | `INFERRED (attribution only)` |
| CYTMA4/TMA5-series Gen4/Gen5 (TT21/TT2100) | different protocol in mainline (`cyttsp4`, `cyttsp5`, HID-descriptor-based) | **unlikely** — our driver uses a hand-rolled 13-byte page and a reset/standby byte, not the Gen4/5 HID descriptor path | `REJECTED by protocol mismatch` |
| CY8CMBR3xxx CapSense Express | address 0x71 appears as a *register* in that TRM, not as a part | **no** — that's a slider parameter register, not a touch controller | `REJECTED` (confusion trap from search hits) |

Notes:

- The I²C address `0x71` is fixed by the board table (`E-169`), not by any
  "standard" CYTTSP default that could be matched against a part's reset value.
- The 11-bit raw coordinate code (`>> 11`) and the 13-byte, two-finger report
  are consistent with the Gen3 Txx3xx report struct, but the lexicographic
  layout (`[Y, X]` interleaved for each finger, little-endian) is an OEM
  variant of the stock struct, so even the "family" match is a strong hint,
  not proof.
- **No string, call graph, or I²C read names a specific part.** The part
  number can only come from the physical die mark or from talking to the
  device (`i2cdetect`/reads on the real bus, UART, or a donor FPC of the same
  `-01A-V2` revision).

---

## 8. Summary of explicit zero-evidence points

Listed plainly so no downstream worker has to rediscover them:

1. **Part number — zero** in strings, symbol table, call graph, and I²C reads.
   No id table, no probe-time identity read, no version byte parsed.
2. **Firmware / bootloader revision of the controller — zero.**
3. **Sensor resolution / geometry from the controller — zero**; `800`/`600` are
   constants in the kernel, not read back.
4. **Register map beyond page `0x00` — zero**; only the page pointer and the
   standby byte use register `0x00`.
5. **Probe-time I²C activity — zero**; `probe` does GPIO + input + IRQ setup
   only.
6. **Resume-time I²C activity — zero**; reset is a GPIO pulse.
7. **Rotation sense — zero** from FPC photo, pinmux, strings, kernel symbols,
   and panel geometry; both candidate mappings stay in code as `UNKNOWN`.
8. **COG die mark — zero** legibility in the available teardown crop; image
   analysis could not resolve it.

---

## 9. What would settle this

In order of cost:

- **Device in hand, serial console (`ttyS1` @ 115200):** run the shipping
  kernel's `cytts_touch` against the real bus; observe any init-path prints
  (`shy Cytts …`) and probe `/sys`/proc for whatever the vendor driver
  published. Report rate and resolution fall out of live input events.
- **I²C probe from userspace on the running device:** the read page at `0x71`
  is known; bytes 7–8 and the header fields that the OEM driver ignores could
  be captured and compared against CYTTSP register definitions; a scan of all
  7-bit addresses would reveal whether the chip exposes anything else under a
  different slave address (e.g. a bootloader interface).
- **Better macro photo of the COG** (different angle/lighting) or the same
  `-01A-V2` flex from another unit.
- **Donor FPC / panel of the same revision**, read under a microscope.
- **Patent / OEM datasheet search** against "Inferpoint" + the specific flex
  revision and the board date (2013-09-16).

Until then, code and documentation must continue to treat the part number and
rotation sense as `UNKNOWN`, and any candidate from §7 as unconfirmed.

---

## 10. Cross-references

- `research/hardware/TOUCH-PROTOCOL.md` — protocol + report layout (authoritative)
- `research/EVIDENCE-177.md` — E-177 entry
- `research/hardware/HARDWARE-INVENTORY.md` (both copies) — E-046, E-094
- `research/EVIDENCE-INDEX.md` — E-169 (`cytts_touch`), E-170 (family), E-177 (protocol)
- `crates/platform-rk29/src/touch.rs` — protocol as code (CYTOPS driver)
- `crates/platform-rk29/src/board.rs` — `CYTTS_TOUCH` row (addr `0x71`, bus 1)
- `research/kernel/BOARD-CONFIG.md` — I²C client table
- `docs/hardware/HARDWARE-UNKNOWNS.md` — Q-006
- Factory kernel symbols: `inferpoint_ts_probe` `0xC0686B4C`,
  `inferpoint_ts_work` `0xC06870AC`, `inferpoint_ts_isr` `0xC0687074`,
  `inferpoint_ts_id` `0xC07E8734`

No code was modified by this pass.