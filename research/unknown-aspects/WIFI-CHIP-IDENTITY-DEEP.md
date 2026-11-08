# Wi-Fi / Bluetooth / storage chip identity — deep pass (kernel symbols + native strings)

**Device:** teXet TB-176FL (RK2906, board `IDIG P020 V1.1`, 2013-09-16).
**Primary sources:** factory kernel `research/device/rkflashtool/kernel-from-device.bin`
(Linux 2.6.32.27, `RK29` SDK), its native strings in
`/tmp/wifi-deep/kernel.strings` (25,242 lines), the factory firmware build path
(`/mnt/vdisk/songhongyang/rk2906_bk6024fl/Bk6024L_Texter/kernel/...`),
`research/device/TEARDOWN-EVIDENCE.md`, `research/kernel/BOARD-CONFIG.md`,
`research/hardware/BOARD-DATA-RESOURCES.md`, `research/hardware/POWER-TREE.md`,
and `research/EVIDENCE-INDEX.md`.
**Scope:** identification only. No code edits, no register writes.
**Status:** Wi-Fi identity is `VERIFIED`; Bluetooth identity remains `UNKNOWN`;
storage identity is `VERIFIED` for the fitted NAND and `UNKNOWN` for any
removable/SDIO card at runtime.

---

## 1. Executive summary

| Subsystem | Identified part | Interface / driver | Confidence |
|---|---|---|---|
| Wi-Fi | **Realtek RTL8188EUS** (RTL8188E family, USB 2.0, 802.11n 1×1, 2.4 GHz) | USB host (DWC OTG), Realtek `rtl8188eu` / RTL871X core, Rockchip wrapper `rkwifi`/`rockchip_wifi` | `VERIFIED` (photo mark + firmware strings) |
| Bluetooth | **No Bluetooth chipset identified** in the kernel strings. The only BT-related code is the generic Linux `rfkill` core and the board's `rk29sdk_rfkill` wrapper; no `btusb`, `hci_uart`, `btrtl`, `rtk_bt*` or vendor BT driver is present | unknown / likely absent as a distinct chip | `UNKNOWN` (no driver strings; teardown shows no BT IC) |
| Storage (main) | **Micron MT29F32G08CBACA** — **4 GiB**, x8 MLC, 48-pin TSOP-I | `rk29xxnand` / `rknand_base.c` v4.40, MTD | `VERIFIED` (top mark) |
| Storage (removable / SDIO) | No factory ID. The SoC has an `rk29_sdmmc` host on two ports plus an eMMC clock gate, but board data lists only `rk29xxnand`; runtime cards would appear as dynamic `SDIO_ID=%04X:%04X` | `rk29_sdmmc.c`, MMC core | `UNKNOWN` (dynamic) |

Important correction relative to the earlier "RTL8188EU(S) USB dongle" guess:
the teardown proves a soldered **RTL8188EUS** module on a blue daughterboard,
not a dongle, and the firmware's own `rtl8188e_iol_efuse_patch`,
`UpdateHalRAMask8188EUsb`, `drivers/net/wireless/rtl8188eu/.../odm.c` and
`Realtek 8188EU USB WiFi driver (Powered by Rockchip,Ver %s)` strings belong
to that exact part. RTL8188EUS is the **USB** member of the family; the SDIO
member is RTL8188ETV, so the earlier open question "USB vs SDIO" is closed:
**Wi-Fi is USB-attached**.

---

## 2. Evidence base and anchor strings

Kernel banner (native string):

```
Linux version 2.6.32.27 (songhongyang@xrz123-OptiPlex-780) (gcc version 4.4.0 (GCC) ) #1870 PREEMPT Thu Jan 23 10:16:11 CST 2014
```

Build-directory leak (native string):

```
/mnt/vdisk/songhongyang/rk2906_bk6024fl/Bk6024L_Texter/kernel/arch/arm/include/asm/dma-mapping.h
```

This confirms the kernel was built for the **BK6024 / Bk6024L** board family
(the same identifier printed on the PCB silkscreen) and is the
RK2906 text-reader branch, not a generic RK2918 SDK image.

 RK2906/RK29 pin mux table is carried as a string table in the image; the
relevant names are listed in §6.

---

## 3. Wi-Fi — native kernel evidence

### 3.1 Driver paths and core

Driver source path strings in the image:

```
drivers/net/wireless/rtl8188eu/hal/OUTSRC/odm.c
drivers/mmc/host/rk29_sdmmc.c    (generic host, not the Wi-Fi chip)
```

Driver announcement and identity strings:

```
Realtek 8188EU USB WiFi driver (Powered by Rockchip,Ver %s) init.
3.31_test
8188eu
rtl8188eu
IEEE 802.11gn
```

ODM/HAL calibration symbol-style strings (selected):

```
rtl8188e_iol_efuse_patch
UpdateHalRAMask8188EUsb
phy_SimularityCompare_8188E
phy_PathB_IQK_8188E / phy_PathA_IQK_8188E
PHY_LCCalibrate_8188E / phy_APCalibrate_8188E / phy_IQCalibrate_8188E
odm_ConfigBB_PHY_8188E / odm_ConfigBB_AGC_8188E / odm_ConfigMAC_8188E
odm_ConfigRF_RadioA_8188E / odm_ConfigRF_RadioB_8188E
ODM_RA_TxRPT2Handle_8188E / odm_RateUp_8188E / odm_RateDown_8188E
```

Module parameter tree (native strings, namespace `8188eu.`):

```
8188eu.rtw_notch_filter 8188eu.rtw_80211d 8188eu.rtw_mc2u_disable
8188eu.rtw_fw_iol 8188eu.rtw_max_roaming_times 8188eu.rtw_hw_wps_pbc
8188eu.rtw_hwpwrp_detect 8188eu.rtw_hwpdn_mode 8188eu.rtw_enusbss
8188eu.rtw_antdiv_type 8188eu.rtw_antdiv_cfg 8188eu.rtw_wifi_spec
8188eu.rtw_low_power 8188eu.rtw_smart_ps 8188eu.rtw_power_mgnt
8188eu.rtw_rf_config 8188eu.rtw_lowrate_two_xmit 8188eu.rtw_ampdu_amsdu
8188eu.rtw_rx_stbc 8188eu.rtw_ampdu_enable 8188eu.rtw_cbw40_enable
8188eu.rtw_ht_enable 8188eu.rtw_busy_thresh 8188eu.rtw_vcs_type
8188eu.rtw_vrtl_carrier_sense 8188eu.rtw_wmm_enable 8188eu.rtw_mp_mode
8188eu.rtw_channel 8188eu.rtw_network_mode 8188eu.rtw_lbkmode
8188eu.rtw_rfintfs 8188eu.rtw_chip_version 8188eu.rtw_channel_plan
8188eu.rtw_initmac 8188eu.if2name 8188eu.ifname 8188eu.rtw_regulatory_id
8188eu.rtw_ips_mode
```

The core carries the Realtek 871x stack:

```
RTL871X: %s(%s) _rtw_down_sema(...) return _FAIL, break
RTL871X: set ssid [%s] fw_state=0x%08x
RTL871X: set pairwise key to hw ... TKIP-2 AES-4 ...
RTL871X: start auth ... auth success, start assoc
```

which is the shared Realtek 818x/871x firmware-offload implementation, not a
bare GNU/Linux mac80211 stack.

Platform wrapper strings:

```
rkwifi
Create class rkwifi_class failed.
rockchip_wifi_shutdown....
rockchip_wifi_exit_module
rockchip_wifi_init_module
rockchip_wifi_shutdown
```

RFKILL integration:

```
rk29sdk_rfkill
poweronpin
<6>bt turn on power
<6>bt shut off power
<6>bt shouldn't shut off power, wifi is using it!
fail to rfkill_allocate************
failed to rfkill_register,rc=0x%x
```

This shows the board file uses an `rk29sdk_rfkill` platform device that powers
the Wi-Fi (and a phantom BT) rail from the same GPIO domain and shares the
regulator/refcount between them even though no BT device string is present.

Power control. The board asks for the Wi-Fi power rail explicitly:

Native string:

```
GPIO_WIFI_POWER
<3>%s: GPIO_WIFI_POWER  gpio_request(%d) failed
--shy 8188 wifi  RK29_PIN6_PB2 init  %d--
Request GPIO for WIFI POWER error!
```

Kernel-recovered board config gives the same rail as an absolute number:

```
board init requests GPIO 0xCA (202) named "GPIO_WIFI_POWER"
```

`0xCA` = `RK29_PIN6_PB2` (port 6, bank B, pin 2) under the image's
`port * 32 + bank*8 + pin` numbering, so the two readings agree. The same
native line says the USB connect/firmware path is `phy_power_en`, with a
request failure printed as `-------request RK29_PIN6_PB0 fail--------`. At
least one adjacent GPIO (`PB0`) is also probed, most likely a secondary power
or phy-power-en pin for the same USB host/integrated PHY.

### 3.2 Wi-Fi is on USB, not SDIO

The image has a full `rk29_sdmmc` SDIO host and the generic MMC SDIO core:

```
drivers/mmc/host/rk29_sdmmc.c
rk29_sdmmc.0 / rk29_sdmmc.1
hclk_emmc
SDIO_ID=%04X:%04X
MODALIAS=sdio:c%02Xv%04Xd%04X
```

but no native Wi-Fi build string carries an SDIO class/vendor/device binding
such as `sdio:c00v024cdXXXX`, `8188es/8189es`, `rtl8188es`, or an SDIO
firmware blob name. Coupled with the `rtl8188e_iol_efuse_patch`,
`UpdateHalRAMask8188EUsb` and `Realtek 8188EU USB WiFi driver ...` strings on
one side and the teardown (`RTL8188EUS` on a USB daughterboard with a 24 MHz
crystal and an `ANT`/`EARF` antenna) on the other, the conclusion is that the
fitted Wi-Fi is a **USB** device behind the DWC OTG host. There is **no SDIO
device ID for Wi-Fi embedded in this kernel image**; the `SDIO_ID` format above
would only be populated at runtime if a removable SDIO card is inserted.

No `0BDA:8179` (or any USB VID:PID) string is compiled into the kernel;
the Realtek USB device VID/PID would come from the USB descriptor at runtime
and is therefore also an open item. External sources list RTL8188EUS as
`0BDA:8179`, but that value is not present in the kernel image examined here.

### 3.3 Hardware / teardown corroboration

From `research/device/TEARDOWN-EVIDENCE.md` §2.4:

```
RTL8188EUS
D6J83P1
GD39        <- date code: 2013, week 39
TAIWAN
```

plus a 24.000 MHz crystal, an `SL` inductor, an `A15HB` transistor, an `ANT`
test point with a coax pigtail, and a gold `EARF` antenna element on the blue
daughterboard. The silkscreen `BK6024L` next to the module does not match a
Beken part in any catalogue and is treated as a board variant code
(`NOT FOUND / UNKNOWN` in the evidence index).

---

## 4. Bluetooth

No Bluetooth controller identity can be established from the kernel image.

Positive/neutral evidence:

- The string `bluetooth` occurs only in the generic
  `net/rfkill/core.c` RFKILL type-name table (`bluetooth`, `ultrawideband`,
  `wimax`, `wwan`, `wlan`) and in the `RFKILL_NAME`/`RFKILL_TYPE` sysfs
  templates.
- There is **no** HCI, `btusb`, `hci_uart`, `btrtl`, `bpa10x`, BlueZ or
  vendor BT driver string in the 25,242 lines.
- `blem`/`bcm*` hits (`bcm4329`, `tbcm4329`) are short ASCII fragments in
  compressed/unmapped regions of the image and do not form a driver/module name
  with a surrounding path; they are treated as noise, not evidence. No Broadcom
  SDIO Wi-Fi/Bluetooth combo driver is present (`b43`, `brcm*`, `ssb` all
  return no matches).
- The image's only wireless driver source path is
  `drivers/net/wireless/rtl8188eu/...`; Realtek `RTL8188EUS` is a Wi-Fi-only
  1T1R device and has no companion Bluetooth silicon.
- Teardown of the blue daughterboard lists only the Realtek chip, a 24 MHz
  crystal, RF parts and an antenna. No second BT module or secondary 32.768 kHz
  crystal is transcribed.

The only "BT" code paths that exist are the board's `rk29sdk_rfkill`
wrapper:

```
<6>bt turn on power
<6>bt shut off power
<6>bt shouldn't shut off power, wifi is using it!
```

which means the reference board template registered a BT power domain sharing
the Wi-Fi regulator, but on this hardware that domain either drives an
unpopulated module position or a module that is not fitted. The same sharing
string is the reason rfkill refuses to drop power while Wi-Fi is using the
rail.

Conclusion: **Bluetooth chip identity is not determined by this evidence set and
is most likely "not fitted / not used" on this PCB.** Runtime verification
would be a missing `/sys/class/rfkill` device or a missing `hci0` node; if a
device node exists, it must be read on the board (`/proc/bus/usb`, `lsusb`,
`/sys/bus/sdio/devices`, `dmesg`) because no identity is compiled in.

---

## 5. Storage — native kernel / board evidence

### 5.1 Main (NAND) storage

Native strings:

```
rknand_base.c version: 4.40 20120824
rk29xxnand
mtdparts=   (command-line token, parsed by the kernel core)
rk29xxnand: ... (mtd partition names, as evidenced elsewhere)
```

From the factory partition cmdline (E-008): `mtdparts=rk29xxnand:...`, i.e. the
internal block device is the SoC's NAND controller, not SD/eMMC. The NAND
controller base address is at the RK29 family `0x10500000` with IRQs 59/60
(tree evidence; `RK2906`-specific delta is not confirmed).

Physical part (teardown, `VERIFIED`):

```
Micron 29F32G08CBACA  -> MT29F32G08CBACA
32 Gbit = 4 GiB, x8, 2-bit/cell MLC, 48-pin TSOP-I, 3.3 V
```

This is consistent with the kernel's own `mtdparts` ending at 1.15 GiB plus a
`user` partition covering the rest of a 4 GiB device (Q-001, still blocked on
UART for exact geometry: page size, OOB, block count).

DMA and driver housekeeping strings:

```
rk29-dma-sdmmc0   (used for SDMMC, not NAND)
rk29xxnand driver entries above
```

### 5.2 SD/MMC host controller (SDIO devices are dynamic, not compiled in)

The SoC has an SDMMC controller family. Native strings:

```
rk29_sdmmc
rk29_sdmmc.0
rk29_sdmmc.1
hclk_emmc
drivers/mmc/host/rk29_sdmmc.c
rk29_sdmmc_sdcard_suspend
rk29_sdmmc_stop_dma / rk29_sdmmc_start_command / rk29_sdmmc_set_ios
MMC0 receive the message ... from VOLD
Manual reset for SDMMC0/SDMMC1/SDMMC2
```

SDIO core identity format (what the kernel will print for any card that is
inserted):

```
SDIO_ID=%04X:%04X
MODALIAS=sdio:c%02Xv%04Xd%04X
SDIO_CLASS=%02X
SDIO
```

No static SDIO vendor/device tuple is present, so **there is no on-board SDIO
card identity compiled into this kernel image.** Any SDIO device (Wi-Fi, BT,
SD card) will only be identifiable at runtime from those prints.

The SDMMC0 and SDMMC1 pin functions carried by the mux table:

SDMMC0:
```
clkout   GPIO1_D[0]   cmd   GPIO1_D[1]
data0    GPIO1_D[2]   data1 GPIO1_D[3]
data2    GPIO1_D[4]   data3 GPIO1_D[5]
data4    GPIO1_D[6]   data5 GPIO1_D[7]
data6    GPIO2_A[0]   data7 GPIO2_A[1]
detect   GPIO2_A[2]   write protect GPIO2_A[3]
power en GPIO5_D[5]
```

SDMMC1:
```
clkout   GPIO1_C[7]   data3 GPIO1_C[6]
data2    GPIO1_C[5]   data1 GPIO1_C[4]
data0    GPIO1_C[3]   cmd   GPIO1_C[2]
writeprt GPIO1_C[1]   detect GPIO1_C[0]
power en GPIO5_D[6]
```

eMMC-only functions (8-bit + control) are also in the mux table, but note
that **no `emmc` resource is present in the board-data resource table** (§5.3);
the eMMC strings are a SoC capability, not proof of a fitted eMMC.

### 5.3 Board-data resources (what this board actually declares)

Decoded from the factory kernel board data
(`tools/kernel-recover/parse_board_data.py`, `research/hardware/BOARD-DATA-RESOURCES.md`):

```
ebc reg   0x10114000..0x10117FFF   MEM  16 KiB
ebc buf   0x6BE00000..0x6BFFFFFF    MEM   1 MiB  (waveform window)
lcdc reg  0x1010C000..0x1010FFFF    MEM  16 KiB
gpu_base  0x10120000..0x10123FFF    MEM  16 KiB
win1 buf  0x6BF00000..0x6C7FFFFF    MEM   9 MiB  (panel framebuffer window)
gpu_mem   0x70000000..0x70000000    MEM   window
gpu_irq / lcdc irq / ebc irq         IRQ  41/45/47
```

There is **no** `mmc`, `emmc`, `sdio` or `rknand` named resource in that table,
and `win0 buf` does not occur anywhere (only `win1 buf`), which matches a
single E-Ink panel. The main non-volatile storage is therefore the NAND driver,
not an eMMC/SD block device.

---

## 6. Regulator / PMIC pins and identifiers

### 6.1 Chips actually present (kernel strings + recovered I2C table)

`tools/kernel-recover/recover_board_config.py` (`research/kernel/BOARD-CONFIG.md`
§2) decoded the I2C client table from the board init:

| Client | Bus | 7-bit address | Driver string | Role |
|---|---|---|---|---|
| `rtc_hym8563` | 1 | `0x51` | `rtc-hym8563` | RTC |
| `tps65185` | 2 | `0x68` | `pmic-tps65185-i2c` / `pmi(tps65185)` | E-Ink panel PMIC, VCOM, sequencing |
| `cytts_touch` | 1 | `0x71` | `cytts (inferpoint)` | capacitive touch controller |
| `act8931` | 1 | `0x5B` | `act8931` | main PMIC + charger |

A fifth row, `encrypt` at `0x3D`, exists in `.rodata` but is never registered by
the board init.

### 6.2 TPS65185 — E-Ink panel rails

Driver strings:

```
drivers/regulator/pmic-tps65185-i2c.c
tps65185
tps65185-i2c
pmic_driver_tps65185_i2c hw_init failed.
papyrus-pwr / papyrus-vcom-ctl
papyrus_hw_send_powerdown
tps65185_probe_after_ebc
papyrus_set_enable / papyrus_set_vcom_voltage / papyrus_set_vcom1 / papyrus_set_vcom2
papyrus_set_vadj / papyrus_set_int_en1
papyrus: detected device with ID=%02x (TPS6518%dr%dp%d)
```

This PMIC is specifically the panel's rail set (AVDD/VPOS/VNEG, VCOM,
temperature-sensor interface). Native mux table also names the VCOM pin:

```
gpio0b5_ebcvcom_smcblsn0_name
```

so the panel's VCOM control is on **GPIO0_B[5]**. The SoC's EBC power is
gated on **RK29_PIN5_PD2** (186):

```
shy ebc_power_off ... RK29_PIN5_PD2 == %d
shy ebc_vcom_power_on / shy ebc_vcom_power_off
```

and the front-light control line is the **same** GPIO 186 (`"backlight ctr"`),
which is why the E-Ink power and backlight share a pin number in the log.

### 6.3 ACT8931 — main rails + charger

Driver strings:

```
act8931
act8931_i2c_probe / act8931_i2c_read / act8931_i2c_remove
act8931_dcdc_set_voltage / act8931_ldo_set_voltage
act8931_dcdc_enable / disable / set_mode
act8931_ldo_enable / disable / set_mode
act8931_charge_init / act8931_charge_io_init / act8931_charge_timer_init / act8931_charge_timer_callback
shy 1224 act8931_set_init
act_ldo1 / act_ldo2 / act_ldo3 / act_ldo4
regulator / setup_regulators
act8931: only lowpower and pwm mode (error strings)
```

Native strings `act8931_set_init` names only `act_ldo1..4`, while the
board-data blob declares:

```
ACT_LDO1..4 and ACT_DCDC1..3, each with a programmable range of 600000..3900000 uV
```

so the driver tables five to seven rails depending on source. The driver's own
name table only exposes `act_ldo1..4` and `act_dcdc1..2` (the third DCDC is a
board/data-vs-driver discrepancy, E-114). The board-provided, rail-specific
voltages are programmed at runtime and are not in the image; the declared
range is 0.6–3.9 V for every rail.

The board init also requests a `charge led` by number:

```
GPIO 0x81 (129) named "charge led"
```

### 6.4 Wi-Fi power regulator / rfkill pins

```
GPIO 0xCA (202) = RK29_PIN6_PB2 named "GPIO_WIFI_POWER"
```

plus the secondary request logged as:

```
-------request RK29_PIN6_PB0 fail--------   (phy_power_en)
```

Observed pins from native logs:

| Signal | Value | Source string |
|---|---|---|
| Wi-Fi power enable | `RK29_PIN6_PB2` / GPIO 0xCA | `GPIO_WIFI_POWER`, `--shy 8188 wifi RK29_PIN6_PB2 init` |
| Phy power enable | `RK29_PIN6_PB0` | `phy_power_en`, `request RK29_PIN6_PB0 fail` |
| EBC panel power / front-light control | RK29_PIN5_PD2 (186) | `shy ebc_power_off`, `backlight ctr` |
| Panel VCOM | GPIO0_B[5] (`ebcvcom`) | mux table `gpio0b5_ebcvcom_smcblsn0_name` |
| Charge LED | GPIO 0x81 (129) | `charge led` |

### 6.5 SD/MMC regulator/detect pins

From the mux table (capability level, not proven board wiring):

```
SDMMC0 pwren  GPIO5_D[5]
SDMMC0 detect GPIO2_A[2]
SDMMC0 write protect GPIO2_A[3]
SDMMC1 pwren  GPIO5_D[6]
SDMMC1 detect GPIO1_C[0] (shared with uart0_cts_n)
SDMMC1 write protect GPIO1_C[1] (shared with uart0_rts_n)
```

### 6.6 PMIC identifiers (native strings / recovered addresses)

```
TPS65185 at I2C bus 2, address 0x68   (E-Ink rails, papyrus driver)
ACT8931 at I2C bus 3, address 0x5B   (main PMIC / charger)
HYM8563 at I2C bus 0, address 0x51   (RTC)
CYTTSP/Infineon InTouch at I2C bus 2, address 0x71   (touch)
```

The VCOM voltage on this board is handled through the OEM's `encrypt` device
(`drivers/hwmon/encrypt/`, `IOCTL_VCOM_VOLTAGE_STATE`, `vcom_voltalge1..5`);
the `encrypt` row at `0x3D` is present in `.rodata` but is not registered by
the board init, so who owns it is not settled.

---

## 7. Open unknowns (explicit)

1. **Bluetooth silicon identity.** No BT driver, no HCI transport, no RF part
   other than the Realtek Wi-Fi module. Most likely not fitted; needs device-side
   confirmation (`lsusb`/`dmesg`/rfkill sysfs) if a `hci0` node ever exists.
2. **Wi-Fi USB VID:PID at runtime.** Not compiled in; board must expose it
   (`0BDA:8179` is the external catalogue value, not a kernel string).
3. **SDIO device IDs.** None are compiled into the image; the kernel only prints
   `SDIO_ID=%04X:%04X`/`MODALIAS=sdio:c...` for inserted cards.
4. **Whether eMMC is actually fitted.** eMMC pinmux and clock strings exist,
   but the board-data resource table contains no `emmc`/`mmc` entry and the
   main non-volatile device is `rk29xxnand`.
5. **Whether any SD/MMC card is present in the slot.** The host controller is
   present, but no default card IDs exist.
6. **NAND geometry beyond density.** Density is settled (Micron 4 GiB);
   page/OOB/blocks and partition geometry (`/proc/mtd`) need UART.
7. **Wi-Fi regulatory/efuse calibration and antenna pairing.** `EARF` antenna
   and calibration blob are hardware-side; no values in the kernel.
8. **ACT8931 per-rail set points and the third DCDC.** Board data declares 7
   rails with a 0.6–3.9 V range; the driver names 6 and does not list
   set-points.
9. **`phy_power_en` / `poweronpin` mapping.** Adjacent GPIO names are logged, but
   their exact function (USB phy, panel high-voltage, etc.) is not documented.
10. **`BK6024L` and `IDIG P020` silkscreen meaning.** No public decode; board
    variant code rather than a chip ID.
11. **`encrypt` device (0x3D) owner and implementation.** VCOM voltage selection
    lives there, but the board init does not register its row.
12. **Frontlight hardware details.** PWM0 on GPIO1_B5 with control on GPIO 186 and
    ceiling 52 (brightness code); LED count, series/parallel, and frequency are
    unknown.
13. **SDMMC0 vs SDMMC1 physical slot wiring.** Pinmux capability is known; which
    port is wired, powered and routed to a slot is not.

---

## 8. Conclusion

- The Wi-Fi chip is a **Realtek RTL8188EUS on USB**, driven by the
  `rtl8188eu`/RTL871X stack wrapped in Rockchip's `rkwifi`/`rockchip_wifi`
  platform driver. Power is sequenced from **GPIO 0xCA (RK29_PIN6_PB2)**, with
  a secondary phy-power request on **RK29_PIN6_PB0**.
- There is **no compiled-in SDIO device identity** for Wi-Fi; SDIO on this board is
  represented only by the generic `rk29_sdmmc` host and the kernel's runtime
  `SDIO_ID=%04X:%04X` format.
- **Bluetooth is not identified by any kernel symbol or native string** and there
  is no BT driver in the image. The blue module on the teardown is Wi-Fi-only,
  so the `rk29sdk_rfkill` BT power strings are treated as an unused/shared
  power domain.
- The main storage chip is a **Micron MT29F32G08CBACA 4 GiB MLC NAND** behind
  `rk29xxnand`/MTD. The board-data and string evidence also show a two-port
  `rk29_sdmmc` SD Host and eMMC-capable pinmux, but no eMMC/SD resource is
  declared by the board and the on-card identities are dynamic.
- The regulator surface is a **TPS65185** (E-Ink rails, I2C bus 2, `0x68`) plus
  an **ACT8931** (main rails + charger, I2C bus 1, `0x5B`), with VCOM on
  **GPIO0_B[5]** and panel power on **RK29_PIN5_PD2**.

Confidence tags follow this repository's convention:
`VERIFIED` / `CORROBORATED` / `INFERRED` / `UNKNOWN`. Items left `UNKNOWN`
are intentionally not guessed; they require the UART console or the physical
device.
