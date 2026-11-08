# The live console — captured (2026-11-08)

> **Continued 2026-11-08:** the console turned out to be a **root shell**, not
> just a log, and the full live inventory — `/proc/iomem`, the I²C map, the
> touch geometry, the framebuffer, the MTD layout, the E-Ink HAL and the
> **waveform source** — is in **`research/device/LIVE-CONSOLE-FACTS.md`**
> (`E-180` … `E-193`). This page keeps the boot-log capture itself.

**Status: the console route is OPEN.** The factory boot log was captured from
the live book over the four UART test pads, at 115200 8N1, with a CH341A
USB-TTL adapter. This is the first *live* device evidence in the project:
everything before it came from the firmware image.

**Raw capture:** `research/device/uart/live/boot-20261108-160448.log`
(device data, git-ignored; the quoted lines below are the evidence).

---

## 1. The capture itself

| Item | Value |
|---|---|
| Adapter | WCH **CH341A**, node `/dev/cu.wchusbserial10` (VID `1a86`) |
| Speed | **115200 8N1** — `rk29_serial rk29_serial.1: baud:115200` appears in the log itself |
| Console | `console [ttyS1] enabled, bootconsole di…` |
| Wiring | adapter TX → board **RX** pad, adapter RX → board **TX** pad, GND → GND, **VCC from the Mac's USB** |
| Bootloader | `SecureBootEn = 0`, `Boot ver: 2013-03-08#2.37` |

The adapter enumerates on macOS under WCH's own driver, so the node is
`cu.wchusbserial*` — the repository's UART helpers did not look for that name
before this session and now do (`E-179`).

## 2. What the log settles

### 2.1 The waveform address — `VERIFIED` live

```text
wav_addr = 6be00000
```

The bootloader itself prints the waveform window. This is the same address the
static analysis had (`E-024`, `E-043b`): **`0x6BE00000`**, the 1 MiB window
`ebc buf`. It is now a *measured* fact, not an inference. The loader also
prints `wav = 9714` and `OtpBlk 7fe OtpBlk 7ff` — the OTP blocks it read.

### 2.2 The DRAM — `VERIFIED` live

```text
DDR DEBUG: DDR3 Device
DDR DEBUG: DDR3 Device, Bank=8, COL=10, Total Capability=256MB
DDR DEBUG: init success!!! freq=330MHz
DDR DEBUG: CSR:0x0, RSLR0:0x9, RSLR1:0x0, RDGR0:0x50, RDGR1:0x55
```

**256 MiB DDR3**, 8 banks, 10 column bits, initialised at **330 MHz**. The
init registers (`CSR`, `RSLR0/1`, `RDGR0/1`) are printed verbatim — the first
live look at the DDR controller's own configuration on this board.

### 2.3 The console and the E-Ink mux

```text
rk29_serial rk29_serial.1: baud:115200
console [ttyS1] enabled, bootconsole di…
rk29_ebc io mux set ok!
```

The **EBC IO mux** the panel hangs off is configured by the kernel itself
(`rk29_ebc io mux set ok!`) — the mux our model reproduces as the GRF write
(`E-174` item `C-5`).

### 2.4 The power chain — the parts the static pass could only name

```text
regulator: ACT_LDO3: 600 <--> 3900 mV normal standby
regulator: ACT_DCDC1: 600 <--> 3900 mV normal standby
act8931_set_init
papyrus: detected …
```

* the **ACT8931** charger/PMIC registers its regulators: `ACT_LDO3`,
  `ACT_DCDC1` (600–3900 mV);
* the **TPS65185** (`papyrus`) driver probes and detects its chip — the
  message is interleaved with other console output in this capture, so the
  **chip id is not yet legible**; it is `BLOCKED_HARDWARE` until a clean
  capture shows it.

### 2.5 Storage, in the words of the driver

```text
FTL INFO:Version …
rknand_buffer.c version: 4.38 20121130!
Creating 00-0x000000800000 : "misc"
000001000000 : "kernel"
000002000000 : "boot"
000003000000 : "recovery"
000012000000 : "backup"
0x000019400000-0x000039400000 : "userdata"
```

The partition map the **running kernel** creates matches the one in the
factory image (`research/factory-firmware/extracted/PARTITION-MAP.md`) — and
the log adds the **byte** addresses (`kernel` at `0x00100000` = 0x8000
sectors). The `FTL INFO` line is the Rockchip flash translation layer; the
kernel's NAND driver is `rknand_buffer.c` **version 4.38 (2012-11-30)**.

### 2.6 The peripherals, all confirmed live

| Log line | What it proves |
|---|---|
| `rk29_i2c.2: i2c-2: RK29 I2C adapter` | the I²C controller numbering is visible |
| `i2c_add_driver … rtc_hym8563` / `rtc_hym8563 0-0051: setting system clock to 2012-…` | the RTC at `0x51`, **bus 0** in the kernel's own numbering |
| `rk29-adc` … `isLowBatteryAndnoUsb==0` | the battery ADC driver and its USB-aware low-battery path |
| `RK29 Backlight Driver Initialize` | the front-light driver |
| `cyttsp_touch_i2c_hw_reset: finish` | the touch controller's hardware reset completes |
| `rk29-pl330` `Num_Chans-7 Num_Peri-20` | the DMA controller |
| `vpu: power on` / `VPU_SERVICE: Compatible HW found` | the VPU |
| `rk29fb_probe ok` | the framebuffer |
| `MMC0 receive the message sd-No-Media from VOLD` | the SD slot is **present but empty** |
| `rtl8188e_iol_…` / `RTL871X: nolinked` / `efuse_patch` | the **RTL8188EUS** Wi-Fi chip, seen live |
| `adb_open`, `enabling adb` | adb comes up — which is why the Mac sees the device |
| `NR_IRQS:388` | the IRQ space |
| `Freeing initrd memory: 896K` / `9301K data, 160K init, 0K highmem` | the initrd is 896 KiB; the kernel's own footprint |
| `CPU SRAM: copied c091f600 to fef03000 - fef03228` | the SoC's internal SRAM at **`0xFEF03000`** |

### 2.7 The clock tree

```text
Clocking rate (aphclk_cpu/pclk_cpu/aclk_periph/hclk_cpu/…) 300/288/300/150/75/37/144/72/36 MHz (20110909)
```

### 2.8 The CPU — an open question this capture raises

The banner line is interleaved with other output, but it contains a **numeric
processor id**:

```text
… processor [413fc082] revision 2 (ARM…
```

`0x413FC082` is the ARM part number of the **ARM926EJ-S** — an **ARMv5TE**
core. If that is the real hardware id (read from the coprocessor, not
compiled in), then the SoC is **not** a Cortex-A8 and this project's
`armv7a-none-eabihf` firmware target would be wrong for it.

**This is deliberately left `UNKNOWN` until the banner is captured clean** —
the console interleaving makes the surrounding words unreadable, and the
distinction between "the id the kernel read from the hardware" and "a string
compiled into a generic SDK kernel" matters. A power-cycle with the watcher
running settles it in one capture.

## 3. What is still open after this capture

* the **TPS65185 chip id** (`papyrus: detected …`) — the message is garbled;
* the **CPU id / ISA level** (see §2.8) — needs a clean banner;
* the **`/proc/iomem` map** — a console that reaches a shell would give it
  directly; the kernel's own banner is not a substitute;
* the **E-Ink panel's part number and waveform container** — `wav_addr` is
  now known, but its *contents* are the vendor blob, still not in the image;
* the **touch controller's part number** — the driver name is now legible
  (`cyttsp_touch_i2c_hw_reset`), which is a Cypress/Infinite **cyttsp**;
* **the rotation direction** of the touch space.

## 4. Reproduction

```bash
# the adapter must be powered from the Mac's USB, never from the book's 3.3V pad
scripts/uart-console-watch.py --port /dev/cu.wchusbserial10 --baud 115200
# then power-cycle the book
```

The watcher reopens the port when the adapter disappears and timestamps every
chunk, so the boot log lands in `research/device/uart/console-watch-*.log`.
