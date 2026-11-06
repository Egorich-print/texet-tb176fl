# TPS65185 E-Paper Power Chain in the Factory Binary

Status: **research-grade, evidence-backed**. No firmware source was modified.
Confidence labels follow `research/EVIDENCE-INDEX.md`: `VERIFIED` for bytes that were
read directly out of the recovered factory kernel, `CORROBORATED` where an external
datasheet confirms them, `INFERRED` where the code implies but does not prove a value,
and `UNKNOWN` where the fact cannot be settled without the device or its schematic.

## 1. Question and scope

This note deepens `E-047` / `E-171` / `C-6` (the TPS65185 power/VCOM handshake) for the
teXet TB-176FL. It answers three sub-questions using only the factory kernel binary
and its recovered symbol table:

1. Where is the TPS65185 driver in the binary, and how is it reached?
2. What register transactions does it perform, in what order, with what values?
3. Which pieces are still unknown and require hardware or the TPS65185 datasheet?

The factory kernel was carved from `research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img`
with `tools/kernel-recover/recover_factory_kernel.py` → `kernel_0.Image` + `System.map`;
every offset below is a **kernel-file offset** and every VA follows the measured rule
`VA = offset + 0xC0408000` (`research/kernel/BOARD-CONFIG.md §1`). Nothing here is a guess
about the *device*; the few hardware-sided values that are not measurable are listed
explicitly in §9.

## 2. Identity and placement of the part

| Fact | Value | Evidence |
|---|---|---|
| Part | TI TPS65185 ("papyrus") E-Ink PMIC | kernel strings `pmic-tps65185-i2c.c`, source path `drivers/regulator/pmic-tps65185-i2c.c` at VA `0xC087A867` |
| Own driver name | *papyrus* (`papyrus-pwr`, `papyrus-vcom-ctl` regulators) | strings at VA `0xC087A8CD` (`papyrus-pwr`) and `0xC087A8E1` (`papyrus-vcom-ctl`) |
| I2C address | `0x68` | board init record at kernel-file `0x1EB28`, bus **2** (registration sequence sets `mov r2,#2` before `rk29xx_i2c_register_device`) — `research/kernel/BOARD-CONFIG.md §2` |
| Init order | probed *after* the EBC (`tps65185_probe_after_ebc`) | symbol `tps65185_probe_after_ebc` at VA `0xC05AC26C` in `System.map` |
| Temperature source | the TPS65185 internal ADC (signed byte), with an NTC fallback path in the EBC driver | `papyrus_hw_read_temperature` at `0xC05AC360`, `tps65185_temperature_get` at `0xC05AC3F4` |

The PMIC's host side is not a proprietary bus: it hangs on the Rockchip I2C adapter
and the kernel's own board init registers four clients, of which two are power-related —
`tps65185 @ 0x68` (bus 2) and `act8931 @ 0x5B` (bus 1). The ACT8931 is the *main* PMIC /
charger and is out of scope here; this note covers the TPS65185 rail/VCOM chain only
(`research/kernel/BOARD-CONFIG.md §2`, `§4`).

## 3. GPIOs that belong to the chain

Recovered from `papyrus_probe` (VA `0xC05AC0C4`) and the GPIO mux table
(`research/kernel/BOARD-CONFIG.md §5`):

| GPIO (decimal / hex) | Kernel name | Role in chain | Evidence |
|---|---|---|---|
| 217 / `0xD9` | `papyrus-pwr` | PMIC enable / wake line; the firmware toggles it as a `<10 ms + ...>` sequence | `papyrus_probe` `gpio_request(0xD9, "papyrus-pwr")` at VA `0xC05AC128`…`0xC05AC130` |
| 209 / `0xD1` | `papyrus-vcom-ctl` | VCOM control line, driven during `ebc_power_on`/`_off` and during `tps65185_vcom_set` | `papyrus_probe` `gpio_request(0xD1, "papyrus-vcom-ctl")` at VA `0xC05AC134`…`0xC05AC140` |

Probe sequence (VA `0xC05AC0C4`–`0xC05AC24C`):

1. `kmem_cache_alloc` for the private object;
2. constants written into that object:
   - `+0x0A = 0x03`, `+0x10 = 0xE1`, `+0x11 = 0x55`,
     `+0x12 = 0x1B`, `+0x13 = 0xC0`, `+0x44 = board value` (`0x44` load at `0xC05AC110`);
3. request GPIOs `0xD9` and `0xD1` (a failure prints `<3>papyrus: cannot reserve GPIOs`,
   VA `0xC087A8EA`);
4. `msleep(0x6E)` = 110 ms, then `msleep(0x32)` = 50 ms;
5. `i2c_get_adapter(1)` (error string `cannot get I2C adapter %u`, VA `0xC087A90C`);
6. `papyrus_hw_get_revid()` reads **register `0x10`** and returns the chip id;
7. print `<6>papyrus: detected device with ID=%02x (TPS6518%dr%dp%d)` (VA `0xC087A92A`);
8. on success store the handle at the board global `0xC095F4C8 + 0x94` and re-read the id
   into `+0x9C`.

The failure message `pmic_driver_tps65185_i2c hw_init failed.` at VA `0xC087A99C` is printed
by `tps65185_probe` when papyrus does not come up.

## 4. Likely init sequence

The driver does not power the panel in `probe`. Panel power is an explicit, late operation
gated by a global flag at `+0xA4` (set to `1` only in `tps65185_probe_after_ebc`,
VA `0xC05AC29C`). The sequence below is the *code path*, with VAs:

**A. Discovery (once, in `tps65185_probe` at `0xC05AC6D8`)**
- `tps65185_probe` (board device) calls `papyrus_probe(global+4)` (`0xC05AC0C4`);
- on success it calls `papyrus_hw_power_req(global+4, /*on*/ 0)` with `arg = 0`,
  i.e. the **power-down** side of the handshake is executed once at probe time
  (`0xC05AC730`–`0xC05AC734`), then the global flag `+0xA4 = 1` is set.
- This means the rails are left *off* after probe; the board boots with the panel unpowered.

**B. Power ON (`tps65185_power_set(1)` → `papyrus_hw_power_req(priv, 1)`,
`0xC05AC6A8` → `0xC05AC570`)**
1. GPIO `0xD9` driven to the value in `+0x48` (which is `1`) — `0xC05AC584`–`0xC05AC590`;
2. `msleep(10)` — `0xC05AC594`–`0xC05AC598`;
3. cached ENABLE value at `+0x08` gets bit 5 set, then `papyrus_hw_setreg(priv, 1, value)`
   — register **0x01 (ENABLE)** written (`0xC05AC59C`–`0xC05AC5B8`);
4. `papyrus_hw_setreg(priv, 1, 0xAF)` — a second write of **ENABLE = 0xAF**
   (`0xC05AC5BC`–`0xC05AC5D0`);
   on failure this prints `<3>papyrus: I2C send error: %d` (VA `0xC087A7E7`);
5. `papyrus_hw_getreg(priv, 1, &status)` reads ENABLE back and **polls** the
   I2C transaction status (`0xC05AC5F4`–`0xC05AC604`), printing
   `<3>papyrus: I2C read error: %d` on failure (`0xC087A82C`);
6. success falls through to the timestamp store at `+0x003C`.

So the effective bring-up write is **ENABLE = 0xAF** (binary `10101111`), i.e. the firmware
turns on the rails it cares about in one shot and never uses individual rail bits
from this path.

**C. Power OFF (`tps65185_power_set(0)` → same function, `r1 == 0`,
`0xC05AC608`)**
1. `register 0x01 (ENABLE) = 0x6F` (`0xC05AC608`–`0xC05AC618`);
2. `msleep(*+0x44)` — `0xC05AC620`–`0xC05AC624`;
3. cached ENABLE has bit 5 cleared (`0x6F & ~0x20 = 0x4F`) and `register 0x01 = 0x4F`
   is written again (`0xC05AC628`–`0xC05AC63C`);
4. if the system is suspended, GPIO `0xD9` is toggled with the negated value
   of `+0x48` and the console gets `__gpio_get_value` debug (`0xC05AC644`–`0xC05AC678`);
5. on I2C failure the error is logged (`0xC05AC684`…, pool `0xC087A8B2`);
6. timestamp stored at `+0x3C`.

**D. VCOM set (`tps65185_vcom_set(level)`, VA `0xC05AC424`)**
requires the global flag `+0xA4 != 0` else returns `-1`
(`0xC05AC424`–`0xC05AC458`):
1. GPIO `0xD9 = 1`, `msleep(10)`;
2. `papyrus_set_vcom_voltage(level)` updates the cached bytes at `+0x0B` and `+0x0C`
   (`0xC05ABC90`), which are the VCOM1/VCOM2 register images;
3. `register 0x03 = cache[+0x0B]` — **VCOM1** (`0xC05AC488`–`0xC05AC494`);
4. `register 0x04 = cache[+0x0C]` — **VCOM2** (`0xC05AC498`–`0xC05AC4A8`);
5. `cache[+0x0C] |= 0x40` and re-write **register 0x04 = cache[+0x0C]** (`0xC05AC4AC`–`0xC05AC4C4`)
   — the firmware *sets* bit 6 of VCOM2 every time it programmes VCOM (see §6);
6. poll **register 0x07 (INT1)** until bit 0 is clear:
   `papyrus_hw_getreg(priv, 7, &byte)` in a loop with `msleep(50)` between retries,
   up to the 32-byte buffer (`0xC05AC4D4`–`0xC05AC4FC`);
7. GPIO `0xD9 = 0`, `msleep(10)`, then GPIO `0xD9 = 1`, `msleep(10)`;
8. verification read: `register 0x03` and `register 0x04` are read back;
   return `0` only if *both* I2C transactions return `0`.

**E. Temperature get (on demand)**
- `tps65185_temperature_get(global)` at `0xC05AC3F4`:
  if the global handle is unset → `0`;
  if the first word of the handle is `> 0x2B` (43) → return `0x28` (40 °C) directly;
  otherwise call `papyrus_hw_read_temperature` (channel param passed through).
- `papyrus_hw_read_temperature` (`0xC05AC360`):
  1. `register 0x0D = 0x80` — writes TMST1 with the start-conversion bit;
  2. poll `register 0x0D` up to 50 times:
     wait for bit 5 set and bit 7 clear (conversion finished, not busy);
  3. `msleep(10)` on the error path;
  4. `register 0x00` (TMST_VALUE) is read as a *signed* byte and stored both
     in the caller's output and in the global at `+0x04`.

## 5. VCOM: five external presets, not five open-loop values

The panel-backplane bias is **not** set by the TPS65185 driver directly. The kernel has
a separate OEM device, `encrypt` on I2C `0x3D`, and the VCOM level is chosen through it:

- string at VA `0xC088BB66`/`0xC088BB70`: `vcom 0219 encrypt is IOCTL_VCOM_VOLTAGE_STATE=%d`;
- five named levels appear contiguously: `vcom_voltalge1 … vcom_voltalge5`
  (strings at `0xC088BC14`, `0xC088BC23`, `0xC088BBB6`, `0xC088BBC5`, `0xC088BBD4`);
- `tps65185_vcom_set` is therefore the *actuator* and the `encrypt` device is the
  *selector*: user space calls `IOCTL_VCOM_VOLTAGE_STATE` on `/dev`-style encrypt node,
  which in turn drives `tps65185_vcom_set(n)`.

Five is the number that the firmware exposes, not the number of voltages the TPS65185
can produce (the PMIC's VCOM amplifier is 9-bit, 0–5.11 V per the datasheet). The actual
mV value for each of the five presets lives in the `encrypt` handling path, not in a
readable constant, and is therefore listed as unknown (§9).

## 6. Register map as used by the firmware (external datasheet cross-check)

The I2C register numbers used in `papyrus_hw_setreg / _getreg` are the TPS65185's own
addresses. Mapping the firmware's usage to the part's documented register map
(`CORROBORATED` against the TI TPS65185 datasheet, not re-derived byte-for-byte in
this repo):

| Reg | TPS65185 name | Used by firmware as | VA of evidence |
|---|---|---|---|
| `0x00` | TMST_VALUE | signed temperature byte (read in `papyrus_hw_read_temperature`) | `0xC05AC3DC` |
| `0x01` | ENABLE | bit-masked power state `0xAF` (on) / `0x6F → 0x4F` (off); bit 5 is set/cleared even in the hardware handshake | `0xC05AC5B4`, `0xC05AC608`, `0xC05AC638` |
| `0x03` | VCOM1 | written/read-back in `tps65185_vcom_set` from cached byte `+0x0B` | `0xC05AC488` |
| `0x04` | VCOM2 | written/read-back from cached byte `+0x0C`; bit 6 set on every program (`cache[+0x0C] |= 0x40`) | `0xC05AC498`, `0xC05AC4AC` |
| `0x07` | INT1 (INT_STATUS1) | polled for bit 0 during the VCOM programming window | `0xC05AC4EC` |
| `0x0D` | TMST1 | written `0x80` to start conversion, then polled for bits `0x20` (ready) and `0x80` (busy) | `0xC05AC370`, `0xC05AC3A8`, `0xC05AC3B4` |
| `0x10` | REVID | read once at probe; ID string `TPS6518%dr%dp%d` | `0xC05AC094` (`papyrus_hw_get_revid`) |

Constants that the firmware programs into the TPS65185 sequencing registers are
visible as bytes in the private object:

| Object field | Value | Meaning (inferred from TPS65185 UPSEQ/DWNSEQ registers) |
|---|---|---|
| `+0x10` | `0xE1` | UPSEQ0 — close to the part's default `0xE4`, i.e. the factory changed the rail power-up order | `0xC05AC0F0`–`0xC05AC0FC` |
| `+0x11` | `0x55` | UPSEQ1 (likely unchanged from default `0x55`) | `0xC05AC0F4`–`0xC05AC0FC` |
| `+0x12` | `0x1B` | DWNSEQ0 (default `0x1E`; changed) | `0xC05AC100`–`0xC05AC104` |
| `+0x13` | `0xC0` | DWNSEQ1 (default `0xE0`; changed) | `0xC05AC108`–`0xC05AC10C` |

Which rail each sequencing slot represents is not decodable from these four bytes alone;
the TPS65185 datasheet maps the slots to rails, but the external interpretation is
not verified against this board and is out of scope for this note.

## 7. Voltage levels: what can and cannot be stated

- **VPOS/VNEG gate-driver rails**: the TPS65185 produces 22 V / −20 V boosted rails and
  tracks ±15 V source-driver LDOs (part datasheet). The firmware does not print or store
  the panel's chosen millivolts for this board; the `VADJ` register (`0x02`) is programmed
  from a cache byte `+0x0A = 0x03`, and that byte is a *selector*, not a mV value.
  Conversion to millivolts is datasheet-side and was not verified on this device
  → `UNKNOWN` (per-board).
- **VCOM**: set in five presets through the `encrypt` device (§5); the range of the
  TPS65185 VCOM amplifier is 0–5.11 V (9-bit). The five presets' millivolts are not in
  the binary as constants; they may be factory-trimmed into the `encrypt` chip or into
  OTP. `UNKNOWN`.
- **VADJ (source-driver tracking)**: selector byte `0x03`, i.e. the third of the part's
  six-to-eight VADJ codes; millivolts unknown. `INFERRED` (selector only).
- **Temperature**: returned as a signed Celsius byte from register `0x00`, with the PMIC's
  own conversion; the EBC side clamps values above 43 °C to 40 °C
  (`tps65185_temperature_get`, `0xC05AC3F4`…`0xC05AC41C`).
- **No main-PMIC rails are covered here**: ACT8931 (`0x5B`, bus 1) owns the SoC/board
  rails; its per-rail set voltages are also runtime properties (see `docs/hardware/POWER-TREE.md`).

## 8. Open unknowns

1. **Millivolt values of the five VCOM presets** and whether they are stored in the
   `encrypt` device, in panel EEPROM/OTP, or in user-space state.
2. **`VADJ` and UPSEQ/DWNSEQ slot-to-rail mapping** for this specific panel
   (external datasheet mapping, not verified against the wiring).
3. **Panel enable rails actually wired** to the TPS65185 (AVDD/VPOS/VNEG/VCOM/VGH/VGL)
   and whether the `0xAF` / `0x6F` bit patterns are the correct subsets for them
   (`Q-007`).
4. **Electrical timings** (msleep 10/50/110 and the conversion poll) are the firmware's;
   whether they are minima for this panel is unknown.
5. **Which ioctl value from the `encrypt` device maps to which `tps65185_vcom_set` level**,
   and whether the board state can be read back to recover a preset without hardware.
6. **The I2C adapter index**: `papyrus_probe` requests adapter `1` (`i2c_get_adapter(1)`,
   `0xC05AC194`–`0xC05AC19C`) while the board init places the part on **bus 2**.
   Either the adapter numbering differs between board data and driver init, or the driver
   is binding a different bus than the board table says; this is flagged as a consistency
   check to settle with the device (`research/kernel/BOARD-CONFIG.md §2` already trusts
   the registration sequence, which says bus 2).

## 9. Why this matters and what blocks using it

The firmware side of the chain is now *decoded enough to implement* (probe → power req →
VCOM set → temperature get), and the open issues are hardware-side, not software-side.
Per `docs/flashing/IRREVERSIBLE-FAILURES.md` (failure mode P1) the project must not
program or power the rails from inferred values: every `0xAF`/`0x4F`/VCOM byte above is
what the *factory* writes, and reusing it is safe only once the board wiring and the panel's
voltage limits are confirmed on a meter (`docs/hardware/POWER-TREE.md` "What NOT to do").

Cross-refs: `E-043b`, `E-044`, `E-047`, `E-112`, `E-169`, `E-171`, `E-174`, `Q-003`,
`Q-007`, `C-6`, `C-7`, `C-21`; `research/eink/EBC-FACTORY-DRIVER.md §5`;
`research/kernel/BOARD-CONFIG.md §4`, `§5`; `docs/hardware/POWER-TREE.md`.

## 10. Source anchors (file:VA/offset)

- `research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img` — container;
  carved kernel `kernel_0.Image`, 5 339 176 bytes, sha256 `8d4c01a8…`.
- `System.map` (recovered) entries:
  `papyrus_probe 0xC05AC0C4`, `papyrus_probe (+limits) 0xC05AC24C`,
  `tps65185_probe_after_ebc 0xC05AC26C`,
  `papyrus_hw_power_ack 0xC05AC2AC`, `papyrus_hw_read_temperature 0xC05AC360`,
  `tps65185_temperature_get 0xC05AC3F4`, `tps65185_vcom_set 0xC05AC424`,
  `papyrus_hw_power_req 0xC05AC570`, `tps65185_power_set 0xC05AC6A8`,
  `tps65185_probe 0xC05AC6D8`, `tps65185_remove 0xC05AC750`.
- `pmic-tps65185-i2c.c` string: `0xC087A867`.
- regulator / VCOM-control names: `0xC087A8CD`, `0xC087A8E1`.
- I2C error / adapter / GPIO / ID messages:
  `0xC087A7E7`, `0xC087A82C`, `0xC087A88D`, `0xC087A8B2`,
  `0xC087A8EA`, `0xC087A90C`, `0xC087A92A`, `0xC087A966`, `0xC087A99C`, `0xC087A9C5`.
- Board I2C client table: records at `0x1EB00…0x1EBA0`, mapping file in
  `tools/kernel-recover/recover_board_config.py` (verified against
  `EXPECTED_I2C["tps65185"] = {addr 0x68, bus 2}`).
- VCOM preset strings: `0xC088BB66`, `0xC088BB70`, `0xC088BC14`, `0xC088BC23`,
  `0xC088BBB6`, `0xC088BBC5`, `0xC088BBD4`.
- Recovered disassembly used for all register literals in §§4–6.
