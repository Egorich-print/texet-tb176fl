# TPS65185 Registers, Init Residues and Voltage Levels — Wave 2
# teXet TB-176FL

Status: **research-grade, evidence-backed**. No firmware source or hardware was
modified. Complements `research/unknown-aspects/TPS65185-POWER-CHAIN.md`
(full power-chain decoding) with a register/voltage-level focus.

Confidence labels follow `research/EVIDENCE-INDEX.md`: `VERIFIED` for bytes read
directly out of the recovered factory kernel, `CORROBORATED` where an external
datasheet confirms them, `INFERRED` where code implies but does not prove a
value, and `UNKNOWN` where the fact cannot be settled without the device or
its schematic.

## 1. Part placement (brief)

* Part: TI TPS65185 (“papyrus”) E-Ink PMIC, I2C `0x68`, bus **2**
  (`E-169`, `E-171`). Driver strings live at `pmic-tps65185-i2c.c`
  (`0xC087A867`).
* Host handshake is `papyrus_probe` (`0xC05AC0C4`) → `tps65185_probe`
  (`0xC05AC6D8`) → `tps65185_probe_after_ebc` (`0xC05AC26C`), which sets
  the global enable flag at private `+0xA4`.
* Companion TPS65185 rails: frontlight/SoC rails belong to ACT8931 (`0x5B`,
  bus 1) and are out of scope (see `docs/hardware/POWER-TREE.md`).

## 2. Init sequence residues (register writes, in order)

These are the constants the firmware programs into the TPS65185. They are
**residues**, not voltages: each is a selector/enable mask interpreted by
the part.

### 2.1 Probe-time object constants (private `+0x08..+0x44`)

| Offset | Value | Interpretation | VA anchor |
|---|---|---|---|
| `+0x0A` | `0x03` | VADJ selector byte (third of the part's VADJ codes) | `0xC05AC0EC`–`0xC05AC100` |
| `+0x08` cached ENABLE | bit 5 set before ON | ENABLE rails mask contribution | `0xC05AC59C`–`0xC05AC5B8` |
| `+0x0B` | cached VCOM1 image | programmed to reg `0x03` | `0xC05AC488` |
| `+0x0C` | cached VCOM2 image | programmed to reg `0x04`, then `|= 0x40` | `0xC05AC498`, `0xC05AC4AC` |
| `+0x10` | `0xE1` | UPSEQ0 (rail power-up order; default `0xE4`) | `0xC05AC0F0`–`0xC05AC0FC` |
| `+0x11` | `0x55` | UPSEQ1 (default `0x55`, unchanged) | `0xC05AC0F4`–`0xC05AC0FC` |
| `+0x12` | `0x1B` | DWNSEQ0 (default `0x1E`) | `0xC05AC100`–`0xC05AC104` |
| `+0x13` | `0xC0` | DWNSEQ1 (default `0xE0`) | `0xC05AC108`–`0xC05AC10C` |
| `+0x44` | board value | msleep argument on POWER OFF path | `0xC05AC620` |
| `+0x48` | `1` | papyrus-pwr GPIO idle/enable level | `0xC05AC584` |

### 2.2 Power ON residues (`tps65185_power_set(1)`, `0xC05AC6A8` → `0xC05AC570`)

1. GPIO `0xD9 (papyrus-pwr) = +0x48 (1)`.
2. `msleep(10)`.
3. cached ENABLE gets bit 5 set; `reg 0x01 (ENABLE) = value`.
4. `reg 0x01 (ENABLE) = 0xAF` — **effective bring-up write**.
5. read back `reg 0x01`; I2C status polled.
6. timestamp stored at `+0x3C`.

Net residue: **`ENABLE = 0xAF`** (`10101111`).

### 2.3 Power OFF residues (`tps65185_power_set(0)`)

1. `reg 0x01 (ENABLE) = 0x6F`.
2. `msleep(+0x44)` (board value).
3. cached ENABLE cleared of bit 5 → `0x4F`; `reg 0x01 = 0x4F`.
4. If suspended: GPIO `0xD9 = !+0x48`, with `__gpio_get_value` debug.
5. timestamp stored at `+0x3C`.

Net residues: **`0x6F → 0x4F`**.

### 2.4 VCOM program residues (`tps65185_vcom_set(level)`, `0xC05AC424`)

Requires global flag `+0xA4 != 0` else returns `-1`.

1. GPIO `0xD9 = 1`; `msleep(10)`.
2. `papyrus_set_vcom_voltage(level)` updates `+0x0B` / `+0x0C`.
3. `reg 0x03 (VCOM1) = cache[+0x0B]`.
4. `reg 0x04 (VCOM2) = cache[+0x0C]`.
5. `cache[+0x0C] |= 0x40`; `reg 0x04 = cache[+0x0C]` (**bit 6 set every program**).
6. Poll `reg 0x07 (INT1)` **until bit 0 is set**; `msleep(50)` between retries (≤ 32 tries). The loop is `tst r3,#1` / `beq` back (file `0x1A44F4`/`0x1A44F8`), so it repeats **while** the bit is clear.
7. GPIO `0xD9 = 0`; `msleep(10)`; GPIO `0xD9 = 1`; `msleep(10)`.
8. Verify: read `reg 0x03` and `reg 0x04` back; success iff both reads return 0.

### 2.4b Power-good residues (`power_ack`, `0xC05AC2AC`)

Returns **1 when the rails are good, 0 when they are down**.

1. `reg 0x0F` read into a stack byte.
2. `masked = value & 0xFA`, kept in the caller's slot.
3. `masked == 0xFA` → success (`r7 = 1`), leave the loop.
4. `masked == 0x00` → leave the loop without setting success.
5. any other masked value → `msleep(24)` and retry, up to ten times (`r4 = 0xA`).
6. Return `r7 != 0`.

So **`0xFA` is the good state and `0x00` is the rails down** — the polarity
`E-405` reads from the bytes, and the opposite of the first reading of Board45's
table. The mask ignores bits 0 and 2, so they cannot change the verdict.

### 2.5 Temperature residues (`papyrus_hw_read_temperature`, `0xC05AC360`)

1. `reg 0x0D (TMST1) = 0x80` (start conversion).
2. Poll `reg 0x0D` up to 50 times: ready when bit 5 set and bit 7 clear.
3. Error path: `msleep(10)`.
4. `reg 0x00 (TMST_VALUE)` read as signed byte → caller output + global `+0x04`.

## 3. TPS65185 register map (as used by firmware)

| Reg | Name | Firmware use | VA anchor |
|---|---|---|---|
| `0x00` | TMST_VALUE | signed temperature byte | `0xC05AC3DC` |
| `0x01` | ENABLE | `0xAF` (on) / `0x6F → 0x4F` (off); bit 5 toggled | `0xC05AC5B4`, `0xC05AC608`, `0xC05AC638` |
| `0x02` | VADJ | selector byte `+0x0A = 0x03` (not written as a mV value here) | `+0x0A` anchor `0xC05AC0EC` |
| `0x03` | VCOM1 | cached byte `+0x0B` | `0xC05AC488` |
| `0x04` | VCOM2 | cached byte `+0x0C`; bit 6 set on every program | `0xC05AC498`, `0xC05AC4AC` |
| `0x07` | INT1 (INT_STATUS1) | polled for bit 0 during VCOM window | `0xC05AC4EC` |
| `0x0D` | TMST1 | `0x80` start; ready bits `0x20`/`0x80` | `0xC05AC370`, `0xC05AC3A8`, `0xC05AC3B4` |
| `0x0F` | POWER_GOOD | `power_ack` masks `0xFA`; success iff `(v & 0xFA) == 0xFA` — `0xFA` good, `0x00` down | `0xC05AC2BC` |
| `0x10` | REVID | chip id string `TPS6518%dr%dp%d` | `0xC05AC094` |

GPIOs: `0xD9 (papyrus-pwr)`, `0xD1 (papyrus-vcom-ctl)` (`0xC05AC128`–`0xC05AC140`).

## 4. Voltage markers

These are the **firmware-side markers** that indicate voltage state without giving
a millivolt figure. They are safe to reuse as *observed* residues; they are not
permissions to reprogram rails.

* **Rail enable mask** `ENABLE = 0xAF` (ON) / `0x6F → 0x4F` (OFF): bit 5 is
  toggled even though the mask path; bits encode which TPS65185 rails the
  factory enables (`0xAF` = rails the policy turns on in one shot; this project
  does not split them). `CORROBORATED` as mask layout only.
* **VADJ selector** `+0x0A = 0x03`: third of six-to-eight VADJ codes; selects
  source-driver tracking rail (panel family dependent). `INFERRED` as selector;
  mV value unknown (`UNKNOWN`).
* **VCOM bit marker** `cache[+0x0C] |= 0x40`: bit 6 of VCOM2 is *always* set
  during programming. Whether this bit means “VCOM enable”, “ready”, or a
  polarity flag is datasheet-side (`INFERRED`).
* **VCOM amplifier range marker**: 0–5.11 V, 9-bit (TPS65185 datasheet),
  per-board millivolts `UNKNOWN` (five presets via `encrypt` `0x3D`).
* **Temperature clamp marker**: values reported above 43 °C are clamped to
  40 °C (`tps65185_temperature_get`, `0xC05AC3F4`–`0xC05AC41C`); signed byte
  from reg `0x00`.
* **Factory rail nominal markers** (TPS65185 part, not this board's wiring):
  boosted positive ~22 V (VPOS), negative ~−20 V (VNEG), with ±15 V
  source-driver LDO tracking and a temperature-sensor front end. Whether all are
  actually wired on this PCB is `Q-007` / `UNKNOWN` per `POWER-TREE.md`.

## 5. VCOM methylhexane

The VCOM bias for this panel is **not** a single value. Five presets
(`vcom_voltalge1 … vcom_voltalge5`, strings at `0xC088BC14`, `0xC088BC23`,
`0xC088BBB6`, `0xC088BBC5`, `0xC088BBD4`) are selected through the OEM
`encrypt` device (`0x3D`, `IOCTL_VCOM_VOLTAGE_STATE`) and executed by
`tps65185_vcom_set(n)`; the TPS65185 VCOM amplifier is the actuator (range
0–5.11 V, 9-bit). The per-preset millivolts and the ioctl→level mapping are
not recoverable from this binary (`UNKNOWN`).

“VCOM methylhexane” here is used as the **placeholder label** for the
unrecoverable VCOM-compound value blob believed to be trimmed into the
`encrypt` controller / panel OTP rather than stored as a readable constant —
i.e. no settled byte-for-byte mapping exists in the factory kernel; treat any
reported VCOM “number” as hardware-side until metered.

## 6. Open unknowns (voltage side)

1. Millivolt values of the five VCOM presets (§5).
2. `VADJ` selector `0x03` → millivolts for this panel.
3. Which TPS65185 rails are actually wired (AVDD/VPOS/VNEG/VCOM/VGH/VGL) and
   whether `0xAF`/`0x4F` are correct subsets (`Q-007`).
4. UPSEQ/DWNSEQ slot-to-rail mapping for this panel.
5. Electrical timing minima (10/50/110 ms, conversion poll).
6. Why the panel path's update never completes while every probe path's does —
   `VCOM2` bit 6 after the failed wait is the byte that decides it (`E-405`).

## 7. Safety note

Per `docs/flashing/IRREVERSIBLE-FAILURES.md` (failure mode P1) and
`POWER-TREE.md` “What NOT to do”: do not program or power the rails from
these inferred residues. Values above are what the *factory* writes; reuse is
safe only after board wiring and panel voltage limits are confirmed on a meter.

Cross-refs: `E-043b`, `E-044`, `E-047`, `E-112`, `E-169`, `E-171`,
`E-174`, `Q-003`, `Q-007`, `C-6`, `C-7`, `C-21`.
Source anchors: see `TPS65185-POWER-CHAIN.md §10`.
