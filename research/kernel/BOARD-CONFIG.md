# The board's own configuration, read out of the factory kernel (2026-11-05)

**Question.** `Q-002` (the peripheral map), `Q-006` (the touch controller),
`Q-007` (the charger and the battery) and part of `Q-003` (what drives the
E-Ink panel) all ask the same question: *what is this board actually wired
to?*

**Answer.** The Rockchip RK29 SDK has **no device tree**. Every I2C client,
every GPIO and every power rail the board uses is a static structure
compiled into the board file of the kernel the book actually runs — so the
board's wiring is *in the firmware*, and it can be read out of it.

**Status: read.** The I2C client table, the GPIO requests, the touch
controller's family and the E-Ink controller's control pins are all decoded
below, with a tool that re-derives them from the image on every gate run.
What remains open is the *part numbers* that only the silicon can state
(§7).

---

## 1. Where the configuration lives

The RK29 kernel is a plain Linux 2.6.32.27 image with no DTB anywhere: the
magic `0xD00DFEED` occurs **zero** times in the 162 MB package, and the
kernel's own banner says `Linux version 2.6.32.27 (songhongyang@xrz123-
OptiPlex-780)`. There is nothing to parse — the configuration is *code*.

The board file's entry point announces itself:

```
000062a8  push  {r4, lr}
000062bc  ldr   r1, [pc, #0xdc]      ; -> "machine_rk29_board_init"
000062c0  ldr   r0, [pc, #0xdc]
000062c4  bl    0x39de1c             ; printk
```

So the board's init function is at kernel-file `0x62A8` (VA `0xC040E2A8`),
and everything below is read out of it and of the tables it points at.

**Addressing.** The file → address mapping is *measured*, not assumed:
the string `Linux version` sits at kernel-file `0x3A0D50` and the kernel's
own symbol table puts `linux_banner` at `0xC07A8D50`, so every offset maps
as `VA = offset + 0xC0408000`. The tool re-checks this on every run and
refuses to continue if it does not hold.

## 2. The I2C client table

The registration helper (`rk29xx_i2c_register_device`, kernel-file
`0x12F0C`) copies **40 bytes** from a client record into the new I2C client,
so the records live in `.rodata` as a run of 0x28-byte entries:

```
0001eb00  72 74 63 5f 68 79 6d 38 35 36 33 00 00 00 00 00   "rtc_hym8563"
0001eb10  00 00 00 00 00 00 51 00 00 00 00 00 00 00 00 00
0001eb20  03 00 00 00 00 00 00 00                              -> next record
```

| name | 7-bit address | bus | flags | record |
|---|---|---|---|---|
| `rtc_hym8563` | `0x51` | 1 | 3 | `0x1EB00` |
| `tps65185` | `0x68` | 2 | 0 | `0x1EB28` |
| `encrypt` | `0x3D` | — | 0 | `0x1EB50` |
| `cytts_touch` | `0x71` | 1 | 2 | `0x1EB78` |
| `act8931` | `0x5B` | 1 | 0 | `0x1EBA0` |

The bus numbers are not guessed: the registration sequence carries them.

```
000062d4  ldr  r1, [pc, #0xd0]   ; "rtc_hym8563"
000062d8  mov  r2, #1            ; bus 1
000062dc  ldr  r0, [r4, #0x28]   ; the client record
000062e0  bl   0x12f0c           ; rk29xx_i2c_register_device
```

**The addresses are corroborated by the parts' own datasheets**: the
HYM8563 RTC is `0x51`, the TPS65185 is `0x68`, the ACT8931 is `0x5B` — three
independent matches, which is what makes the reading of the record's
`+0x16` field an address and not a coincidence.

## 3. The touch controller (Q-006)

The kernel ships **exactly one** touch driver:

* `cytts_touch` — the device name, the platform device and the driver;
* its working symbols are named `inferpoint_*` (`inferpoint_ts_init`,
  `inferpoint_ts_work`, `inferpoint_i2c_recv`, `inferpoint_i2c_txdata`),
  its messages say `inferpoint_ts_init` and `--------inferpoint_ts_work---`;
* its own hardware init reports `TPS_GPIO_RESET` and `TPS_GPIO_IRQ`.

and **no** other: there is no `ft5x`, `cst`, `sitronix`, `goodix`, `ilitek`,
`xtouch` or `elan` driver anywhere in the image (the `elan` substring
matches nothing; the `ctp_` hits are netfilter's `nf_conntrack_sctp_*`).

So the touch controller is a **Cypress / Infineon InTouch (CYTOPS)**
controller, on **I2C bus 1 at address `0x71`**.

Its *part number* is still open, and the reason is worth stating: the
CYTOPS driver reads the chip's identity from the controller at probe time
and the firmware does not carry a table of part names — the kernel's only
part-like strings (`ST34555N`, `ST3390N`) belong to something else. The
family is a fact; the part number needs the silicon.

## 4. The e-paper power chain (Q-003, Q-007)

Three chips drive the panel's power and the front light:

* **TPS65185** (`0x68`, bus 2) — a Texas Instruments e-paper display driver
  with a PMIC built in. The OEM's driver for it is called *papyrus*:
  `papyrus-pwr` and `papyrus-vcom-ctl` are its regulators, and the kernel
  has `papyrus_set_enable`, `papyrus_set_vcom_voltage`, `papyrus_set_vcom1`,
  `papyrus_set_vcom2`, `papyrus_set_vadj` and `papyrus_set_int_en1`. At
  probe time it reads the chip id and prints it as
  `papyrus: detected device with ID=%02x (TPS6518%dr%dp%d)`.
* **ACT8931** (`0x5B`, bus 1) — the power management / charger IC.
* **`encrypt`** (`0x3D`) — the OEM's own device, in `drivers/hwmon/encrypt/`.
  It is where the **VCOM voltage** is chosen: the kernel has five levels
  (`vcom_voltalge1` … `vcom_voltalge5`) and an ioctl
  `IOCTL_VCOM_VOLTAGE_STATE`, and the driver announces them with
  `vcom 0219 encrypt is IOCTL_VCOM_VOLTAGE_STATE=%d`.

## 5. The GPIO mux table, and the E-Ink pins

The kernel carries the SoC's GPIO mux table as a string table
(kernel-file `0x457B25` …), each entry naming a pin and the functions it can
carry:

```
000457c3f  "gpio0b5_ebcvcom_smcblsn0_name"
000457c18  "gpio0b6_ebcsdshr_smcblsn1_hostint_name"
000457bfc  "gpio0b7_ebcgdoe_smcoen_name"
000457c5d  "gpio0b4_ebcborder1_smcwen_name"
000457c7c  "gpio0b3_ebcborder0_smcaddr3_hostdata3_name"
```

Two things follow. First, the **console** is confirmed from the board's own
table: `gpio2a5_uart1sout_name` and `gpio2a4_uart1sin_name` — UART1 TX/RX,
exactly what the kernel command line says (`console=ttyS1,115200n8n`).

Second, the **E-Ink panel is not on a proprietary bus**: it is on the SoC's
**SMC (asynchronous memory) interface**, and the table shows the whole of it.
Twenty-eight pins carry an `ebc` function:

| group | pins | functions |
|---|---|---|
| data, low half | `gpio5c0`…`gpio5c7` | `ebcsddo0`…`ebcsddo7` = `smcdata0`…`smcdata7` |
| data, high half | `gpio0c0`…`gpio0c7` | `ebcgdsp`, `ebcgdr1`, `ebcsdce0`…`ebcsdce5` = `smcdata8`…`smcdata15` |
| address | `gpio0b0`…`gpio0b3`, `gpio0d1`, `gpio5d0`, `gpio5d1` | `ebcsdce0/1/2`, `ebcborder0`, `ebcgdclk`, `ebcsdle`, `ebcsdclk` = `smcaddr0`…`smcaddr6` |
| control | `gpio0d0`, `gpio0b4`…`gpio0b7` | `ebcsdoe` = `smcadvn`, `ebcborder1` = `smcwen`, `ebcvcom` = `smcblsn0`, `ebcsdshr` = `smcblsn1` + `hostint`, `ebcgdoe` = `smcoen` |

So the panel is reached over a **16-bit asynchronous memory bus** — sixteen
data lines, seven address lines, two chip selects, write enable, address
valid and output enable — with the EBC controller's own control lines
multiplexed onto it. The `hostdata0..15` and `hostint` aliases are the same
pins seen from the SoC's side: the SoC is the *host* on this bus.

## 6. The GPIOs the board requests by name

The board init asks for two pins by name:

```
00006320  mov  r0, #0xca
00006324  ldr  r1, [pc, #0x94]   ; "GPIO_WIFI_POWER"
00006328  bl   0x1869d8
...
00006364  mov  r0, #0x81
00006368  ldr  r1, [pc, #0x5c]   ; "charge led"
0000636c  bl   0x1869d8
```

So the Wi-Fi power rail is on GPIO `0xCA` (202) and the charge LED on GPIO
`0x81` (129).

## 7. What the bytes do not decide

* **Touch part number.** The family (Cypress/Infinite InTouch) is a fact;
  the part number is read from the chip at probe time.
* **The flags words.** The client records carry flags `3` (RTC), `2`
  (touch) and `0` (the rest); the kernel's own use of those bits is not
  decoded here.
* **GPIO number → pin name.** The kernel's numeric GPIO numbering is not
  decoded in this pass; the *names* are, and the two GPIO requests above are
  given by number, as the kernel gives them.
* **Battery capacity and the front light's brightness steps.** The drivers
  (`rk29_adc_battery`, `rk29_backlight`) are present, but their platform
  data is filled in at runtime and is not read here.

## 8. Reproducing this

```
python3 tools/kernel-recover/recover_board_config.py \
    research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img \
    /tmp/board-out
```

The tool re-carves the kernel, re-measures the address mapping, locates the
board init by the string it announces itself with, decodes the client table
and the GPIO requests, and **fails** if the result disagrees with §2 and §6.
It is part of the gate (`scripts/gate.sh`), which skips the stage — loudly,
and with the gate reporting the skip — where the OEM image is absent.

The same facts as code: `crates/platform-rk29/src/board.rs`.
