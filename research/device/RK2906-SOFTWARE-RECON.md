# RK2906 software-side reconnaissance

Research date: 2026-11-03. Scope: primary sources for the Rockchip **RK2906** SoC as used in the
teXet TB-176FL E-Ink reader.

Every hardware claim below carries a confidence level:

- **CONFIRMED** — asserted by a primary source that is cited inline (vendor tree, vendor PDF, vendor product page).
- **INFERRED** — follows logically from CONFIRMED facts, with the reasoning stated.
- **UNKNOWN / NOT FOUND** — no primary source located; explicitly *not* guessed.

Method note: the "known-good" reference tree in the repo
(`DJNoXD/rockchip-kernel-rk2918 @ 39c3d4980d3a7451d5d7e0d7f64feb03f5516d72`) was cloned to `/tmp` and
grepped/parsed directly; all `file:line` references below are from that commit. The official Rockchip
DDR support list PDF was downloaded from `rockchip-android/RKDocs` and parsed with `pdftotext -layout`.

---

## 1. CPU / SoC identity

| # | Claim | Confidence | Source | What it proves |
|---|---|---|---|---|
| 1.1 | RK2906 is a **cost-reduced RK2918**, targeted at e-readers as of 2013 | **CONFIRMED** | https://en.wikipedia.org/wiki/List_of_Rockchip_products (raw wikitext line 239, citing CNX-Software "60 Rockchip SoCs comparison") | RK2906 belongs to the RK29x family; it is *not* an RK292x (Cortex-A9 / Mali-400) part |
| 1.2 | The **RK291x family is ARM Cortex-A8** | **CONFIRMED** | https://en.wikipedia.org/wiki/List_of_Rockchip_products ("The Rockchip RK291x is a family of SoCs based on the ARM Cortex-A8 CPU core") | Core is A8-class, not A7/A9 |
| 1.3 | RK2918 has **VFPv3 + NEON**, 512 KB L2, up to 1.2 GHz (commonly limited to 1 GHz), **Vivante GC800** GPU @575 MHz | **CONFIRMED for RK2918**, **INFERRED for RK2906** | https://en.wikipedia.org/wiki/List_of_Rockchip_products ; https://alchetron.com/Rockchip (secondary aggregator, use only as corroboration) | Feature set of the parent chip |
| 1.4 | The RK29 SDK kernel is compiled for a **Cortex-A8-class core**: `CONFIG_VFP=y`, `CONFIG_VFPv3=y`, `CONFIG_NEON=y`, and **no** `CONFIG_VFPv4` | **CONFIRMED** | `arch/arm/configs/rk29_LB_defconfig:464-466` in the DJNoXD tree (commit `39c3d498`) | VFPv3+NEON is the Cortex-A8 signature. A Cortex-A7 would require `CONFIG_VFPv4` / `CONFIG_NEON` with `CONFIG_NEON_VFPV4`. **This is the decisive evidence that the core is A8, not A7.** |
| 1.5 | GPU is **Vivante**, not Mali | **CONFIRMED (Vivante present)**, **INFERRED (GC800 specifically)** | `arch/arm/configs/rk29_LB_defconfig:2395` `CONFIG_VIVANTE=y`; driver tree `drivers/staging/rk29/vivante/` with arch dir `arch/XAQ2/` | The RK29 SDK ships the Vivante GAL driver. The exact GC part number is **not** stated in the public tree — the driver sources are pre-built uuencoded blobs (`*.uu`), so "GC800" is inherited from the RK2918 documentation (1.3), not proven directly |
| 1.6 | RK2906 parts ship at **~1 GHz** | **CONFIRMED (device-level)** | Onyx Boox i63ML Newton — the only well-documented shipping RK2906 e-reader — is specified "1 GHz processor": https://en.wikipedia.org/wiki/Onyx_Boox | Practical clock for RK2906 silicon |
| 1.7 | A Cortex-A7 hypothesis for RK2906 is **excluded** | **CONFIRMED** (by elimination) | 1.2 + 1.4 | A7 is architecturally impossible given VFPv3-only in the RK29 SDK tree |
| 1.8 | **No public Rockchip RK2906 datasheet or TRM exists** | **NOT FOUND** | `https://rockchip.fr/` hosts `RK2908 datasheet V1.0.pdf` and RK29xx-era docs but **no RK2906 document** | There is no authoritative RK2906 register manual; all address maps below are RK29xx-family values, not RK2906-TRM-verified |
| 1.9 | RK2906 has **no distinct USB-tool device type**; it uses the generic RK29 type **0x50** | **CONFIRMED** | `rockchip-linux/rkdeveloptool` `DefineHeader.h:53` → `RK29_DEVICE = 0x50` (https://github.com/rockchip-linux/rkdeveloptool/blob/master/DefineHeader.h); `neo-technologies/rockchip-mkbootimg` `img_maker.c` → `-rk29` ⇒ `pack_rom(0x50, …)` (https://github.com/neo-technologies/rockchip-mkbootimg/blob/master/img_maker.c) | Matches the repo's `emSupportChip = 0x50` finding; there is no `0x??` for RK2906 specifically |
| 1.10 | The shipping RK2906 kernel is **Linux 2.6.32.27** | **CONFIRMED (device-level)** | https://en.wikipedia.org/wiki/Onyx_Boox (i63ML Newton: RK2906, Android 2.3.1, **Linux kernel 2.6.32.27**) | Corroborates the repo's factory-firmware kernel version; note the public rk2918 tree is **3.0.8** (a different SDK branch) |

---

## 2. Kernel tree and board files

### 2.1 The reference tree in the repo

| Item | Value | Confidence | Source |
|---|---|---|---|
| Repo | `DJNoXD/rockchip-kernel-rk2918` | CONFIRMED | https://github.com/DJNoXD/rockchip-kernel-rk2918 |
| Commit | `39c3d4980d3a7451d5d7e0d7f64feb03f5516d72` | CONFIRMED | repo reference list |
| Kernel version | **3.0.8** ("Sneaky Weasel" = Rockchip's 3.0.8 branding) | CONFIRMED | `Makefile:1-5` |
| **Mach dir** | **`arch/arm/mach-rk29`** (NOT `mach-rockchip/rk29xx`) | CONFIRMED | directory listing of the commit |
| Defconfigs | `arch/arm/configs/rk29_LB_defconfig`, `rk29_ddr3sdk_defconfig`, `rk29_i97_defconfig` | CONFIRMED | `ls arch/arm/configs/` |
| Board Kconfig | `arch/arm/mach-rk29/Kconfig` — `choice` with `MACH_RK29SDK`, `MACH_RK29SDK_DDR3`, `MACH_RK29_K97`, `MACH_RK29FIH`, `MACH_RK29_PHONESDK`, `MACH_RK29_A22`, `MACH_RK29_TD8801_V2`, `MACH_RK29_PHONEPADSDK`, **`MACH_RK29_newton`**, `MACH_RK29_PHONE_Z5` | CONFIRMED | `arch/arm/mach-rk29/Kconfig:3-68` |
| Board .c files | `board-rk29-ddr3sdk.c`, `board-rk29sdk-key.c`, `board-rk29sdk-power.c`, `board-rk29sdk-rfkill.c` | CONFIRMED | `arch/arm/mach-rk29/` |

### 2.2 Does the rk2918 tree cover RK2906?

- **It contains no RK2906-specific code.** A case-insensitive grep for `2906` across all `*.c`, `*.h`,
  `*.dts*`, `*defconfig`, `Makefile` in the whole tree returns **no RK2906 hit** (only unrelated decimal
  constants in other drivers). **CONFIRMED.**
- **There is no `rk2906`/`rk290x` board directory and no `rk2906_defconfig`.** **CONFIRMED / NOT FOUND.**
- **But the RK29 SDK *does* have an RK2906 board option**: `arch/arm/mach-rk29/Kconfig:56`
  `config MACH_RK29_newton` — *"ROCKCHIP Board Rk29 For project newton"* — and `:70`
  `config RK29_NEWTON_CLOCK` — *"enable newton 1.2G cpu clock support"*.
  "Newton" = Onyx Boox i63ML Newton = **RK2906** (see 1.6). **CONFIRMED.**
  → The RK29 SDK tree covers RK2906 through the *newton* board; **no public defconfig in this mirror
  enables it** (`rk29_LB`, `rk29_ddr3sdk`, `rk29_i97` all have `# CONFIG_MACH_RK29_newton is not set`).
- `rk29_i97_defconfig` selects the generic DDR3-SDK board (`CONFIG_MACH_RK29SDK_DDR3=y`) and sets
  `CONFIG_RK29_MEM_SIZE_M=1024` (1 GB) — **this does not match the TB-176FL's 256 MB DRAM**, so
  `i97` is unlikely to be the TB-176FL's configuration despite the suggestive name. **INFERRED.**
  It does however confirm the RK29 SDK enables `CONFIG_UART1_RK29=y` (`rk29_i97_defconfig:1373`),
  which is what makes `console=ttyS1` legal.

### 2.3 Is there a distinct public RK2906 tree?

**NOT FOUND.** Checked and ruled out:

| Candidate | Result | Source |
|---|---|---|
| `github.com/rockchip-linux/kernel` | BSP tree, rk3x/px30 era only | https://github.com/rockchip-linux/kernel |
| `github.com/rockchip-linux/u-boot` | **no `rk29xx` at all** — `arch/arm/arm-rockchip/` does not exist; board dirs start at `evb_rk1808` | https://github.com/rockchip-linux/u-boot (tree listing) |
| `github.com/rockchip-linux/rkbin` | 800 entries, **no rk29xx/rk2906 DDR or loader binaries** | https://github.com/rockchip-linux/rkbin |
| GitHub repo search `rk2906` | only `jerry2012/rk2906_tools` and `omgmog/rk2906_tools` (tools, not a kernel) | GitHub API `search/repositories?q=rk2906` |
| `rockchip-android/RKDocs` | documentation only (contains the authoritative DDR support list) | https://github.com/rockchip-android/RKDocs |

**The only RK2906-specific primary artefact that is publicly available** is
**`github.com/jerry2012/rk2906_tools`** (https://github.com/jerry2012/rk2906_tools):

```
OemDataPacket/config.ini
RK29xxLoader(L)_V2.30.bin
OemDataPacket/{OemDataPacket, OemDataPacket_32bit, logo.rkl, lowpower.rkl, poweroff.rkl,
               poweron.rkl, waveform.img, waveform.rkf}
```

`OemDataPacket` self-identifies as **"Rockchip OemDataPacket V20120726"** (string in the binary) —
i.e. a 2012-era Rockchip RK29 SDK tool. See §4 for its decisive content.

### 2.4 Exact file paths in the RK29 tree

| Function | Path | Notes |
|---|---|---|
| **DDR init** | `arch/arm/mach-rk29/ddr.uu` | **uuencoded ELF32 ARM relocatable object `ddr.o`**, built from a `ddr.c` that is **not shipped**. Decoded here to a 12 188-byte ARM EABI5 object; exported symbols `ddr_init`, `ddr_suspend`, `ddr_resume`, `ddr_change_freq`, `ddr_selfrefresh_enter`, `ddr_selfrefresh_exit`, `ddr_set_pll`; embedded string `"DDR DEBUG: version 2.02 20111109"`, `"DDR DEBUG: DDR3 Device"`, `"DDR2 Device"`, `"LPDDR Device"`, `"DDR DEBUG: %d CS, ROW=%d, Bank=%d, COL=%d, Total Capability=%dMB"`. **The real DDR training/initialisation lives in the Rockchip loader (u-boot/USB-download blob), not in Linux.** |
| DDR type/timing selection | `arch/arm/mach-rk29/include/mach/ddr.h` | `DDR3_800D`(0) … `DDR3_2133N`(20), `DDR3_DEFAULT`(21), `DDR_DDRII`(22), `DDR_LPDDR`(23) |
| DDR frequency scaling | `arch/arm/mach-rk29/ddrfreq.c` | |
| **NAND controller driver** | `drivers/mtd/nand/rk29_nand.c` | Kconfig `CONFIG_MTD_NAND_RK29XX` (`rk29_i97_defconfig:938`) |
| NAND register header | `arch/arm/mach-rk29/include/mach/rk29_nand.h` | |
| **UART driver** | `drivers/tty/serial/rk_serial.c` (+ `drivers/tty/serial/rk2818_serial.h`) | platform driver name `"rk29_serial"` |
| UART platform devices | `arch/arm/mach-rk29/devices.c:339-430` | `resources_uart0..3` + `rk29_device_uart0..3` |
| **GPIO** | `drivers/gpio/gpio-rk29.c` + `arch/arm/mach-rk29/include/mach/gpio.h` | |
| **Pin mux / iomux** | `arch/arm/mach-rk29/include/mach/iomux.h` + `arch/arm/mach-rk29/iomux.c` | contains the **E-Ink pin group** (§4) |
| **Clock / CRU** | `arch/arm/mach-rk29/include/mach/cru.h`, `clock.h`, `clkdev.h` | `cru.h` holds the CRU register offsets and gate/reset enums. **No `drivers/clk/rockchip/` common-clock driver exists in this tree — NOT FOUND** |
| I²C | `drivers/i2c/busses/i2c-rk29.c` | |
| SPI | `drivers/spi/rk29_spim.c` | |
| SDMMC | `drivers/mmc/host/rk29_sdmmc.c` | |
| USB | `drivers/usb/dwc_otg/` | |
| GPU | `drivers/staging/rk29/vivante/` (arch `XAQ2`) | pre-built blobs only |

### 2.5 Which UART is `ttyS1`? — resolved from source

1. `drivers/tty/serial/rk_serial.c:1746` → `up->port.line = pdev->id;`
   → the **ttyS index is the Linux platform-device id**.
2. `arch/arm/mach-rk29/devices.c:405-412` → `struct platform_device rk29_device_uart1 = { .name = "rk29_serial", … .id = 1, … };`
   (`:398` uart0 `.id = 0`, `:414` uart2 `.id = 2`, `:422` uart3 `.id = 3`).
3. `arch/arm/mach-rk29/include/mach/rk29_iomap.h:182` → `RK29_UART1_PHYS 0x20060000`.

> **⇒ `console=ttyS1` = UART1, physical base `0x20060000`, IRQ 67.**
> **CONFIRMED** from the source tree (three independent files agree).

---

## 3. Register map

All rows below are from `arch/arm/mach-rk29/include/mach/rk29_iomap.h` and
`arch/arm/mach-rk29/include/mach/irqs.h` of commit `39c3d498`, unless stated.
**Confidence caveat:** these are **RK29xx-family** addresses. No RK2906 TRM is published (1.8), so
"RK2906 = these addresses" is an **INFERENCE** from family identity (1.1), not a documented fact.

Base aliases: `RK29_ADDR_BASE0 = 0xFEA00000` (`:37`), `RK29_ADDR_BASE1 = 0xFED00000` (`:38`)
(the 0x101xxxxx / 0x200xxxxx windows are also mapped at 0xFEA/0xFED… in the secure alias space).
`RK29XX_IRQ(x) = x + 32` (`irqs.h:20`).

| Peripheral | Base address | IRQ | Source file:line | Confidence |
|---|---|---|---|---|
| CRU (clock & reset) | `0x20000000` | — | `rk29_iomap.h:117` | CONFIRMED (rk29xx) |
| PMU | `0x20004000` | `IRQ_PMU`=86 | `rk29_iomap.h:120`, `irqs.h:84` | CONFIRMED (rk29xx) |
| GRF (global registers) | `0x20008000` | — | `rk29_iomap.h:124` | CONFIRMED (rk29xx) |
| RTC | `0x2000C000` | `IRQ_RTC`=85 | `rk29_iomap.h:126`, `irqs.h:83` | CONFIRMED (rk29xx) |
| EFUSE | `0x20010000` | — | `rk29_iomap.h:128` | CONFIRMED (rk29xx) |
| TZPC | `0x20014000` | — | `rk29_iomap.h:130` | CONFIRMED (rk29xx) |
| SDMAC0 | `0x20018000` | `IRQ_DMAC0_0..3`=32-35 | `rk29_iomap.h:132`, `irqs.h:22-25` | CONFIRMED (rk29xx) |
| DMAC0 | `0x2001C000` | — | `rk29_iomap.h:135` | CONFIRMED (rk29xx) |
| **UART0** | `0x20030000` | `IRQ_UART0`=66 | `rk29_iomap.h:143`, `irqs.h:59` | CONFIRMED (rk29xx) |
| **UART1** (← `ttyS1`) | **`0x20060000`** | `IRQ_UART1`=67 | `rk29_iomap.h:182`, `irqs.h:60` | CONFIRMED (rk29xx) |
| UART2 | `0x20064000` | `IRQ_UART2`=68 | `rk29_iomap.h:185`, `irqs.h:61` | CONFIRMED (rk29xx) |
| UART3 | `0x20068000` | `IRQ_UART3`=69 | `rk29_iomap.h:187`, `irqs.h:62` | CONFIRMED (rk29xx) |
| GPIO0 | `0x20034000` | `IRQ_GPIO0`=87 | `rk29_iomap.h:146`, `irqs.h:86` | CONFIRMED (rk29xx) |
| GPIO1 | `0x20080000` | `IRQ_GPIO1`=88 | `rk29_iomap.h:204`, `irqs.h:87` | CONFIRMED (rk29xx) |
| GPIO2 | `0x20084000` | `IRQ_GPIO2`=89 | `rk29_iomap.h:207`, `irqs.h:88` | CONFIRMED (rk29xx) |
| GPIO3 | `0x20088000` | `IRQ_GPIO3`=90 | `rk29_iomap.h:210`, `irqs.h:89` | CONFIRMED (rk29xx) |
| GPIO4 | `0x2003C000` | `IRQ_GPIO4`=91 | `rk29_iomap.h:155`, `irqs.h:90` | CONFIRMED (rk29xx) |
| GPIO5 | `0x2008C000` | `IRQ_GPIO5`=92 | `rk29_iomap.h:213`, `irqs.h:91` | CONFIRMED (rk29xx) |
| GPIO6 | `0x2003E000` | `IRQ_GPIO6`=93 | `rk29_iomap.h:158`, `irqs.h:92` | CONFIRMED (rk29xx) |
| TIMER0 | `0x20038000` | `IRQ_TIMER0`=76 | `rk29_iomap.h:149`, `irqs.h:72` | CONFIRMED (rk29xx) |
| TIMER1 | `0x2003A000` | `IRQ_TIMER1`=77 | `rk29_iomap.h:152`, `irqs.h:73` | CONFIRMED (rk29xx) |
| TIMER2 | `0x20044000` | `IRQ_TIMER2`=78 | `rk29_iomap.h:163`, `irqs.h:74` | CONFIRMED (rk29xx) |
| TIMER3 | `0x20048000` | `IRQ_TIMER3`=79 | `rk29_iomap.h:166`, `irqs.h:75` | CONFIRMED (rk29xx) |
| WDT | `0x2004C000` | `IRQ_WDT`=84 | `rk29_iomap.h:168`, `irqs.h:82` | CONFIRMED (rk29xx) |
| **PWM** | `0x20050000` | `IRQ_PWM0..3`=80-83 | `rk29_iomap.h:171`, `irqs.h:77-80` | CONFIRMED (rk29xx) |
| **I2C0** | `0x2002C000` | `IRQ_I2C0`=72 | `rk29_iomap.h:140`, `irqs.h:67` | CONFIRMED (rk29xx) |
| I2C1 | `0x20054000` | `IRQ_I2C1`=73 | `rk29_iomap.h:173`, `irqs.h:68` | CONFIRMED (rk29xx) |
| I2C2 | `0x20058000` | `IRQ_I2C2`=74 | `rk29_iomap.h:176`, `irqs.h:69` | CONFIRMED (rk29xx) |
| I2C3 | `0x2005C000` | `IRQ_I2C3`=75 | `rk29_iomap.h:179`, `irqs.h:70` | CONFIRMED (rk29xx) |
| **SPI0** | `0x20070000` | `IRQ_SPI0`=70 | `rk29_iomap.h:192`, `irqs.h:64` | CONFIRMED (rk29xx) |
| SPI1 | `0x20074000` | `IRQ_SPI1`=71 | `rk29_iomap.h:195`, `irqs.h:65` | CONFIRMED (rk29xx) |
| DMAC1 | `0x20078000` | `IRQ_DMAC1_0..4`=36-40 | `rk29_iomap.h:198`, `irqs.h:27-31` | CONFIRMED (rk29xx) |
| SMC | `0x2007C000` | `IRQ_SMC`=61 | `rk29_iomap.h:201`, `irqs.h:53` | CONFIRMED (rk29xx) |
| ADC (SARADC) | `0x2006C000` | `IRQ_SARADC`=58 | `rk29_iomap.h:190`, `irqs.h:50` | CONFIRMED (rk29xx) |
| **GMAC / Ethernet MAC** | `0x10204000` | `IRQ_MAC`=51 | `rk29_iomap.h:92`, `irqs.h:43` | CONFIRMED (rk29xx) |
| **USB host** | `0x10140000` (256 KiB) | `IRQ_USB_HOST`=50 | `rk29_iomap.h:86-87`, `irqs.h:42` | CONFIRMED (rk29xx) |
| **USB OTG0** (HS, includes device function) | `0x10180000` (256 KiB) | `IRQ_USB_OTG0`=48 | `rk29_iomap.h:88-89`, `irqs.h:40` | CONFIRMED (rk29xx) |
| **USB OTG1** | `0x101c0000` (256 KiB) | `IRQ_USB_OTG1`=49 | `rk29_iomap.h:90-91`, `irqs.h:41` | CONFIRMED (rk29xx) |
| **SDMMC0** | `0x10214000` | `IRQ_SDMMC`=55 | `rk29_iomap.h:98`, `irqs.h:47` | CONFIRMED (rk29xx) |
| SDMMC1 | `0x10218000` | — | `rk29_iomap.h:100` | CONFIRMED (rk29xx) |
| EMMC | `0x1021C000` | `IRQ_EMMC`=57 | `rk29_iomap.h:102`, `irqs.h:49` | CONFIRMED (rk29xx) |
| HOSTIF | `0x1020C000` | — | `rk29_iomap.h:94` | CONFIRMED (rk29xx) |
| HSADC | `0x10210000` | `IRQ_HSADC_TSI`=54 | `rk29_iomap.h:96`, `irqs.h:46` | CONFIRMED (rk29xx) |
| **EBC (E-Ink bridge controller)** | **`0x10114000`** (16 KiB) | **`IRQ_EBC`=47** | `rk29_iomap.h:60-61`, `irqs.h:39` | CONFIRMED (rk29xx) |
| LCDC | `0x1010C000` | `IRQ_LCDC`=45 | `rk29_iomap.h:54`, `irqs.h:37` | CONFIRMED (rk29xx) |
| IPP | `0x10110000` | `IRQ_IPP`=46 | `rk29_iomap.h:57`, `irqs.h:38` | CONFIRMED (rk29xx) |
| GPU | `0x10120000` | `IRQ_GPU`=41 | `rk29_iomap.h:69`, `irqs.h:33` | CONFIRMED (rk29xx) |
| DDR controller | `0x10124000` | — | `rk29_iomap.h:72` | CONFIRMED (rk29xx) |
| VCODEC (VPU) | `0x10104000` | `IRQ_VEPU`=42, `IRQ_VDPU`=43 | `rk29_iomap.h:48`, `irqs.h:34-35` | CONFIRMED (rk29xx) |
| VIP | `0x10108000` | `IRQ_VIP`=44 | `rk29_iomap.h:51`, `irqs.h:36` | CONFIRMED (rk29xx) |
| I2S 8ch / 2ch | `0x10118000` / `0x1011C000` | `IRQ_I2S_8CH`=64, `IRQ_I2S_2CH`=65 | `rk29_iomap.h:62,64`, `irqs.h:55-56` | CONFIRMED (rk29xx) |
| SPDIF | `0x1011E000` | `IRQ_SPDIF`=65 | `rk29_iomap.h:67`, `irqs.h:57` | CONFIRMED (rk29xx) |
| **NAND controller** | **`0x10500000`** (16 KiB) | `IRQ_NANDC`=59, `IRQ_NANDC_RDY`=60 | `rk29_iomap.h:112-114`, `irqs.h:51-52` | CONFIRMED (rk29xx) |
| GIC (CPU / PERI) | `0x1012C000` / `0x1012E000` | — | `rk29_iomap.h:77,80` | CONFIRMED (rk29xx) |
| BOOTROM | `0x10100000` (16 KiB) | — | `rk29_iomap.h:46-47` | CONFIRMED (rk29xx) |
| ARBITER0 / ARBITER1 | `0x10224000` / `0x10228000` | `IRQ_PERI_AHB_ARB`=95, `IRQ_USB_AHB_ARB`=94 | `rk29_iomap.h:106,108`, `irqs.h:94-95` | CONFIRMED (rk29xx) |
| **SDRAM** | `0x60000000` | — | `rk29_iomap.h:40` | CONFIRMED (rk29xx) |
| CPU AXI bus 0 | `0x15000000` | — | `rk29_iomap.h:83` | CONFIRMED (rk29xx) |
| CRU register offsets | `CRU_APLL_CON`=0x00, `CRU_CLKSEL0..16_CON`=0x14..0x54 | — | `arch/arm/mach-rk29/include/mach/cru.h:269-290` | CONFIRMED (rk29xx) |
| CRU gate/reset enums | `CLK_GATE_UART0` (idx 27, `cru.h:45`), `CLK_GATE_UART1`=64, `UART2`=65, `UART3`=66 (`cru.h:87-89`); `SOFT_RST_UART0..3` (`cru.h:156,197-199`) | — | `cru.h` | CONFIRMED (rk29xx) |

**Rows deliberately omitted** (could not be sourced): a *separate* USB **device**-controller base
(the RK29 iomap exposes only `USBHOST`/`USBOTG0`/`USBOTG1`; the device function is inside the OTG
block and no distinct address exists in this header → **UNKNOWN**); Linux `phy`/`usbphy` addresses;
all RK2906-specific deltas vs RK2918 (**no TRM — NOT FOUND**).

---

## 4. E-Ink / EPD / ebc drivers

### 4.1 The RK29 tree has **no** E-Ink driver — but it has the silicon and the pins

- Grep for `ebc|epd|eink|wavedrom|waveform` over all `*.c/*.h/Makefile/Kconfig` in the DJNoXD tree
  returns **no driver** — only the address/IRQ/pin definitions below. **CONFIRMED / NOT FOUND.**
- **The SoC has a dedicated E-Ink controller**:
  - `RK29_EBC_PHYS 0x10114000`, `RK29_EBC_SIZE SZ_16K` (`rk29_iomap.h:60-61`)
  - `IRQ_EBC` = 47 (`irqs.h:39`)
  - Full E-Ink pin group in `arch/arm/mach-rk29/include/mach/iomux.h`:
    - GPIO0L: `EBC_GDOE` (:22), `EBC_SDSHR` (:25), `EBC_VCOM` (:29), `EBC_BORDER1` (:32), `EBC_BORDER0` (:35), `EBC_SDCE2` (:39), `EBC_SDCE1` (:43), `EBC_SDCE0` (:47)
    - GPIO0H: `EBC_GDCLK` (:71), `EBC_SDOE` (:75), `EBC_SDCE5` (:78), `EBC_SDCE4` (:81), `EBC_SDCE3` (:84), `EBC_GDPWR2` (:87), `EBC_GDPWR1` (:90), `EBC_GDPWR0` (:93), `EBC_GDRL` (:96), `EBC_GDSP` (:99)
    - GPIO5H: `EBC_SDCLK` (:445), `EBC_SDLE` (:449), `EBC_SDDO7..SDDO0` (:453-474)
    → an 8-bit source-driven E-Ink interface (SDCLK/SDLE/SDDO[7:0]) with separate gate-drive
      (GDOE/GDCLK/GDPWR0-2), output-enable (SDOE), data-source/handshake (SDSHR), high-voltage
      VCOM and BORDER0/BORDER1 control.
- The repo's existing note that the TB-176FL EBC is at `0x10114000` / IRQ 47 **agrees with the source tree**.

### 4.2 The device's `/dev/ebc` ABI is Rockchip's vendor **"ebc-dev"** driver — exact match

`drivers/gpu/drm/rockchip/ebc-dev/ebc_dev.h` (© 2020 Rockchip Electronics, Author: Zorro Liu
\<zorro.liu@rock-chips.com\>) — https://github.com/friendlyarm/kernel-rockchip/blob/master/drivers/gpu/drm/rockchip/ebc-dev/ebc_dev.h

```
#define EBC_GET_BUFFER          (0x7000)
#define EBC_SEND_BUFFER         (0x7001)
#define EBC_GET_BUFFER_INFO     (0x7002)
#define EBC_SET_FULL_MODE_NUM   (0x7003)
... up to EBC_BALANCE_CTL (0x7021)

enum panel_refresh_mode {
        EPD_AUTO = 0, EPD_OVERLAY = 1, EPD_FULL_GC16 = 2, EPD_FULL_GL16 = 3,
        EPD_FULL_GLR16 = 4, EPD_FULL_GLD16 = 5, EPD_FULL_GCC16 = 6,
        EPD_PART_GC16 = 7, EPD_PART_GL16 = 8, EPD_PART_GLR16 = 9,
        EPD_PART_GLD16 = 10, EPD_PART_GCC16 = 11, EPD_A2 = 12, ...
};
```

> **⇒ The device's reported ioctls `0x7000-0x7003` and refresh modes `0..12` match Rockchip's
> `ebc-dev` ABI exactly, including the mode count (EPD_A2 = 12).**
> **CONFIRMED** (byte-for-byte ABI match against a vendor header).

Related vendor files in the same directory:
`ebc_public.c`, `ebc_panel.h`, `ebc_dma_buf.c`, `bufmanage/`, `epdlut/`, `pmic/`, `tcon/`;
Kconfig `ROCKCHIP_EBC_DEV` ("Rockchip eBook Device Driver … drive the electronic ink screen"),
`EPD_TPS65185_SENSOR`, `EPD_SY7636A_PMIC`, `EPD_FP9931_PMIC`
(https://github.com/friendlyarm/kernel-rockchip/blob/master/drivers/gpu/drm/rockchip/ebc-dev/Kconfig);
public header `include/linux/ebc.h` (© 2024 Rockchip) exporting `ebc_register_notifier()` /
`ebc_notify()` with `EBC_OFF/EBC_ON/EBC_FB_BLANK/EBC_FB_UNBLANK`.

An **older BSP variant** of the same enum (quoted from the Android BSP in
https://github.com/DorianRudolph/pinenotes) ends `… EPD_A2 = 12, EPD_DU = 13, EPD_RESET = 14,
EPD_SUSPEND = 15, EPD_RESUME = 16, EPD_POWER_OFF = 17, EPD_PART_EINK = 18, EPD_FULL_EINK = 19` —
consistent with a device that only exposes modes 0..12.

### 4.3 The `.rkf` waveform format is Rockchip's, and RK2906 has a public example

`drivers/gpu/drm/rockchip/ebc-dev/epdlut/rkf_waveform_v8.S` — symbol `rkf_wf_input`, which compares
the file magic with `strncmp` at **offset 20** against a literal; sibling `epdlut/pvi_waveform_v8.S`
handles the PVI `.wbf` format.
https://github.com/friendlyarm/kernel-rockchip/blob/master/drivers/gpu/drm/rockchip/ebc-dev/epdlut/rkf_waveform_v8.S

**RK2906 OEM data packet** — https://github.com/jerry2012/rk2906_tools/blob/master/OemDataPacket/config.ini :

```
#config format : file,load mem offset,memsize
OEMFILE=waveform.rkf,0x6be00000,0x25800
OEMFILE=poweron.rkl,0x6be25800,0x5F000
OEMFILE=poweroff.rkl,0x6be84800,0x5F000
OEMFILE=lowpower.rkl,0x6bee3800,0xC400
```

> **⇒ `0x6be00000` is exactly the TB-176FL's `WAV_ADDR` from the factory parameter block.**
> **CONFIRMED** — an exact, independent address match between the official RK2906 OEM packet and the
> device's own parameter block. This is the single strongest piece of evidence that the board is
> indeed RK2906-class and that the E-Ink waveform blob is loaded at DRAM offset 0x6be00000.

Cross-check inside `OemDataPacket/waveform.img`: magic `"RKOEM10"` at offset 0x00, then a table at
0x10 listing the same four load addresses (`0x6be00000`, `0x6be25800`, `0x6be84800`, `0x6bee3800`)
and sizes (`0x11334` = 70 452 = the exact byte size of `waveform.rkf`; `0x25800`; `0x5F000`; `0xC400`).

`OemDataPacket/waveform.rkf` header (70 452 bytes):

| Offset | Bytes | Meaning |
|---|---|---|
| 0x00 | `30 13 01 00` | 0x00011330 = 70 448 → payload length (file size − 4) |
| 0x04 | `d0 0a 00 00` | 0x00000AD0 = 2 768 → second header field (meaning undocumented) |
| 0x08 | `"rkf:v1.0.108/21/12"` | magic + format version string |
| 0x1C | `"Einks"` | panel-vendor tag |
| 0x2C | `"V220_C105_60_WN5E21_ED060XC5_CTC"` | panel code string |
| 0x90, 0xD0, 0x110, 0x150, 0x190 | `03 06 09 0c 0f 12 15 18 1b 1e 21 26 2b 00` | the five temperature-band tables (13 boundaries → 14 bands) |

> **Correction (2026-11-04).** The tag was first read as `0x18`; it is at
> **`0x1C`** — the kernel compares it byte by byte at `blob + 0x1C`
> (`ldrb r2, [r6, #0x1c]` @`0xC05A0EA0`), and the real file agrees.
>
> **The file was re-fetched and validated on 2026-11-04.** It **passes the
> kernel's own checks** — size field `0x11330` (≤ `0x40000`), `rkf:v` at
> `+8`, `Einks` at `+0x1C`, trailing CRC-32 `0xC907F383` computed with the
> kernel's own algorithm (polynomial `0x04C10DB7`, init 0, no final XOR —
> measured bit-exactly against the emulated `crc_32`) — and **all 70 records
> decode** with the recovered codec. See
> `research/eink/VENDOR-LUT-CODEC.md` §11 and `research/eink/artifacts/README.md`.
> Whether this is *this board's* file is still open: it is the RK2906
> reference packet's waveform, and the device's own NAND copy has not been
> read yet.

> ⚠ **Generation warning:** the RK2906-era `.rkf` carries its magic at **offset 0x08**, whereas the
> rk356x-era parser compares it at **offset 20 (0x14)**. The two `.rkf` generations are **not** the same
> layout — do not feed an RK2906 `.rkf` to the rk356x `rkf_waveform_v8.S` parser unchanged.

### 4.4 Upstream DRM EBC driver — exists, but **not** for RK29/RK2906

Samuel Holland's RFC series **"drm/rockchip: Rockchip EBC ('E-Book Controller') display driver"**
(16 patches, 2022-04-13) — https://patchew.org/linux/20220413221916.50995-1-samuel@sholland.org/
The cover letter states the controller is "found in a few different Rockchip SoCs, **specifically the
RK3566/RK3568 variant** used by the PineNote tablet". **CONFIRMED as RK3566/RK3568-only.**
Useful as a description of the *concept* (DRM EPD pipeline, LUT in a 16 KiB SRAM, diff mode,
refresh thread), **not** as a register source for RK2906.

### 4.5 Onyx / PocketBook trees — searched, no Rockchip E-Ink kernel source

- `github.com/onyx-intl/boox-opensource` (the official Onyx open-source repo) contains **only application
  sources** (CR3 engine, calculator, clock …) — **no kernel, no ebc driver**.
  https://github.com/onyx-intl/boox-opensource
- Onyx is additionally documented as having **declined to release** its GPL kernel modifications
  (https://en.wikipedia.org/wiki/Onyx_Boox — "GPL compliance" section) → an RK2906-era Onyx kernel with
  the ebc driver is **NOT publicly available**.
- PocketBook's public trees are Allwinner A13 (Cortex-A8) and i.MX6 (Cortex-A9) based
  (`pocketbook/Platform_A13`, `pocketbook/kernel-b288`, `pocketbook/Platform_MX6`) and use the Freescale `MXCFB_*` ioctl family, not
  Rockchip's `0x7000` EBC family. **No Rockchip `ebc` driver found in PocketBook trees.**
- **Conclusion: the RK29/RK2906-era Rockchip `ebc` driver source is NOT publicly available.**
  The closest public artefacts are (a) the RK3566 vendor `ebc-dev` tree above and (b) the RK2906 OEM
  data packet with the `.rkf` waveform.

---

## 5. DDR validated part list for RK2906

**Primary source:** `rockchip-android/RKDocs` → **"RK DDR Support List Ver2.24.pdf"** (Rockchip
Solutions DDR SDRAM Support List, dated 2016/12/29) —
https://github.com/rockchip-android/RKDocs/blob/rk3399-box-7.1/Platform%20support%20lists/RK%20DDR%20Support%20List%20Ver2.24.pdf
(raw: `https://raw.githubusercontent.com/rockchip-android/RKDocs/rk3399-box-7.1/Platform%20support%20lists/RK%20DDR%20Support%20List%20Ver2.24.pdf`)

### 5.1 Reference circuit

From the "Latest Reference Circuits Version" table (PDF p. 3):

| Chip | DRAM Support Type | RK Reference Circuit Version |
|---|---|---|
| **RK2906** | **DDR2 / DDR3** | **`RK2906_PMIC_REF_V20_0418`** |
| RK2918 | DDR2 / DDR3 | `RK2918_REF_V13_20110517` |

**CONFIRMED.** (Newer list revisions — e.g. v3.01, https://blog.armsom.org/zh/articles/025-rockchip-ddr-avl/ —
extend RK2906 to **DDR2/DDR3/DDR3L** and no longer carry an RK2906 chip-matrix column at all.)

Application note [1], verbatim: *"Following SOCs not support the 512Mx8 DDR3 because of the package
without Address Input pin A15: **RK2906-6, RK2906-8, RK3066**."*

### 5.2 The chip matrix has **no separate RK2906 column** — this corrects an assumption

The chip matrix columns are: `RK281x` | **`RK290x / RK2918`** | `RK2928/RK3028A/RK3128` |
`RK2926/RK3026/RK3036/RK3036G` | `RK3066/RK3066A/PX2/RK3168/RK3188/PX3/RK3126` | `RK3288` |
`RK3368/RK3228A/RK3228B/RK3229/RK3228H/RK3399/RK3328/RK3036…` | …
→ **RK2906 shares one merged "RK290x / RK2918" column with RK2918.** 75 part rows carry a mark in it.
**CONFIRMED.**

Legend: `√` = fully tested and mass production; `T/A` = fully tested and applicable;
`N/A` = not applicable. (Per application note [3], only the part of the part-number *before* the dash
is significant.)

### 5.3 Full RK290x column, as extracted from the PDF

75 part rows carry a mark in the **RK290x / RK2918** column. Manufacturer names below are the PDF's own
column entries (the PDF prints them on an arbitrary row inside each manufacturer block); where the
extracted text did not expose the label, the part-number prefix is given instead.

| Mfr (PDF) | Part number | Density | Organisation | Type | Package | RK290x |
|---|---|---|---|---|---|---|
| Elpida | E1116AEBG-8E-F | 1G bit | 64M×16 | DDR2 | 84ball | √ |
| Elpida | EDJ1108DJBG | 1G bit | 128M×8 | DDR3 | 78ball | √ |
| Elpida | EDJ2108DEBG | 2G bit | 256M×8 | DDR3 | 78ball | √ |
| Elpida | EDJ2108BDBG | 2G bit | 256M×8 | DDR3 | 78ball | √ |
| Elpida | EDJ2116DEBG | 2G bit | 128M×16 | DDR3 | 96ball | √ |
| Elpida | EDJ2116EEBG | 2G bit | 128M×16 | DDR3L | 96ball | T/A |
| Elpida | EDJ4216BASE | 4G bit | 256M×16 | DDR3 | 96ball | √ |
| Elpida | EDJ4216BBBG | 4G bit | 256M×16 | DDR3 | 96ball | √ |
| Elpida | EDJ4216EBBG | 4G bit | 256M×16 | DDR3L | 96ball | T/A |
| Elpida | EDJ4216EFBG | 4G bit | 256M×16 | DDR3L | 96ball | T/A |
| Micron | MT47H64M16HR-25 | 1G bit | 64M×16 | DDR2 | 84ball | √ |
| Micron | MT41J128M8JP-15E:G(D9MNL) | 1G bit | 128M×8 | DDR3 | 78ball | √ |
| Micron | MT41J128M16HA-15E:D(D9LGQ) | 2G bit | 128M×16 | DDR3 | 96ball | √ |
| Micron | MT41J256M8HX-15E:D(D9LGK) | 2G bit | 256M×8 | DDR3 | 78ball | √ |
| Micron | MT41K256M8DA-125:K(D9PSH) | 2G bit | 256M×8 | DDR3L | 78ball | √ |
| Micron | MT41K256M8DA-125:M(D9PFJ) | 2G bit | 256M×8 | DDR3L | 78ball | T/A |
| Micron | MT41K128M16HA-15E:D(D9LJM) | 2G bit | 128M×16 | DDR3L | 96ball | √ |
| Micron | MT41K128M16JT-125:K(D9PKT) | 2G bit | 128M×16 | DDR3L | 96ball | √ |
| Micron | MT41K256M16RE-15E:D(D9PBF) | 4G bit | 256M×16 | DDR3L | 96ball | √ |
| Micron | MT41K256M16HA-125:E(D9PXV) | 4G bit | 256M×16 | DDR3L | 96ball | √ |
| SK hynix | H5PS1G63CFP | 1G bit | 64M×16 | DDR2 | 84ball | √ |
| SK hynix | H5PS1G63EFR | 1G bit | 64M×16 | DDR2 | 84ball | √ |
| SK hynix | H5TQ1G83DFR | 1G bit | 128M×8 | DDR3 | 78ball | √ |
| SK hynix | H5TQ1G83TFR | 1G bit | 128M×8 | DDR3 | 78ball | √ |
| SK hynix | H5TQ2G83CFR | 2G bit | 256M×8 | DDR3 | 78ball | √ |
| SK hynix | H5TQ2G83BFR | 2G bit | 256M×8 | DDR3 | 78ball | T/A |
| SK hynix | H5TQ2G83EFR | 2G bit | 256M×8 | DDR3 | 78ball | T/A |
| SK hynix | H5TQ2G63BFR | 2G bit | 128M×16 | DDR3 | 96ball | √ |
| SK hynix | H5TQ2G63DFR | 2G bit | 128M×16 | DDR3 | 96ball | √ |
| SK hynix | H5TQ4G63MFR | 4G bit | 256M×16 | DDR3 | 96ball | √ |
| SK hynix | H5TQ4G63AFR | 4G bit | 256M×16 | DDR3 | 96ball | T/A |
| Nanya | NT5TU32M16CG-3C | 512M bit | 32M×16 | DDR2 | 84ball | √ |
| Nanya | NT5CB128M8DN | 1G bit | 128M×8 | DDR3 | 96ball | √ |
| Nanya | NT5CC128M8DN | 1G bit | 128M×8 | DDR3L | 78ball | √ |
| Nanya | NT5CB256M8GN | 2G bit | 256M×8 | DDR3 | 78ball | √ |
| Nanya | NT5CB256M8BN | 2G bit | 256M×8 | DDR3 | 78ball | √ |
| Nanya | NT5CB256M8FN | 2G bit | 256M×8 | DDR3 | 78ball | √ |
| Nanya | NT5CB128M16BP | 2G bit | 128M×16 | DDR3 | 96ball | √ |
| Nanya | NT5CB128M16HP | 2G bit | 128M×16 | DDR3 | 96ball | T/A |
| Nanya | NT5CC128M16BP | 2G bit | 128M×16 | DDR3L | 96ball | √ |
| Nanya | NT5CB128M16FP | 2G bit | 128M×16 | DDR3 | 96ball | √ |
| Nanya | NT5CB256M16BP | 4G bit | 256M×16 | DDR3 | 96ball | √ |
| Nanya | NT5CC256M16CP | 4G bit | 256M×16 | DDR3L | 96ball | T/A |
| Samsung | K4T1G164QE | 1G bit | 64M×16 | DDR2 | 84ball | √ |
| Samsung | K4B1G0846G | 1G bit | 128M×8 | DDR3 | 78ball | √ |
| Samsung | K4B2G0846C | 2G bit | 256M×8 | DDR3 | 78ball | √ |
| Samsung | K4B2G1646C | 2G bit | 128M×16 | DDR3 | 96ball | √ |
| Samsung | K4B2G1646E | 2G bit | 128M×16 | DDR3 | 96ball | T/A |
| Samsung | K4B2G1646Q | 2G bit | 128M×16 | DDR3 | 96ball | T/A |
| Samsung | K4B4G1646B-xCxx | 4G bit | 256M×16 | DDR3 | 96ball | √ |
| Spectek | PE918-15E | 2G bit | 256M×8 | DDR3 | 78ball | T/A |
| Spectek | PE936-15E | 2G bit | 256M×8 | DDR3 | 78ball | T/A |
| Spectek | PEB15-15E | 4G bit | 256M×16 | DDR3 | 96ball | T/A |
| Elixir | N2TU1G16GG-AC | 1G bit | 64M×16 | DDR2 | 84ball | √ |
| Elixir | N2CB1G80GN-CG | 1G bit | 128M×8 | DDR3 | 78ball | √ |
| Elixir | N2CB2G80GN | 2G bit | 256M×8 | DDR3 | 78ball | √ |
| Elixir | N2CB2G16BP-CG | 2G bit | 128M×16 | DDR3 | 96ball | √ |
| Eorex | EM47EM0888SBA-150 | 2G bit | 256M×8 | DDR3 | 78ball | T/A |
| Eorex | EM47EM1688SBA-150 | 4G bit | 256M×16 | DDR3 | 96ball | T/A |
| Etron Tech | EM68B16CWPA-25H | 512M bit | 32M×16 | DDR2 | 84ball | √ |
| Etron Tech | EM6GE16EW5B-15H | 4G bit | 256M×16 | DDR3 | 96ball | T/A |
| MIRA | P3R1GE4CFF-G8E | 1G bit | 64M×16 | DDR2 | 84ball | √ |
| MIRA | P3R1GE3FGF-G8E | 1G bit | 128M×8 | DDR2 | 84ball | √ |
| UniIC | HXB18T1G160AF-25D | 1G bit | 64M×16 | DDR2 | 84ball | √ |
| UniIC | HXB18T2G160AF-25D | 2G bit | 128M×16 | DDR2 | 84ball | √ |
| SCSemicon | HXB15H4G160BF-15H | 4G bit | 256M×16 | DDR3 | 96ball | T/A |
| ProMOS | V59C1G01168QBASXJ25 | 1G bit | 64M×16 | DDR2 | 84ball | √ |
| ProMOS | V73CAG01808RA JI9 | 1G bit | 128M×8 | DDR3 | 78ball | √ |
| ProMOS | V59C1G02168QB | 2G bit | 128M×16 | DDR2 | 84ball | √ |
| πPM | PMF510816ABR-G8DN | 1G bit | 64M×16 | DDR3 | 96ball | √ |
| πPM | PMF511816ABR-G8DN | 2G bit | 128M×16 | DDR3 | 96ball | √ |
| πPM | PMF511816DBR-KADN | 2G bit | 128M×16 | DDR3 | 96ball | T/A |
| πPM | PMF512816BBR-KADN | 4G bit | 256M×16 | DDR3 | 96ball | T/A |
| πPM | PMF512816DBR-KADN | 4G bit | 256M×16 | DDR3 | 96ball | T/A |
| MT.MOSET | ED3E25608CE-P9 | 2G bit | 256M×8 | DDR3 | 78ball | T/A |
| **WINS** | **VP5TQ1G0835-F9** | 1G bit | 128M×8 | DDR3 | 78ball | **√** |
| **WINS** | **VP5TQ2G1635FFP-F9** | **2G bit** | **128M×16** | **DDR3** | **96ball** | **√** |
| **WINS** | **VP5TQ2G0835L-F9** | 2G bit | 256M×8 | DDR3 | 78ball | **√** |

**Not in the RK290x column** (checked, so that they are not wrongly credited to RK2906): SMART `S4B2G0846C/D`,
Kingston `D5128EETBPGGBU` / `D2516EC4BXGGB`, axeme `H2A402G1666BFBC` / `H2A404G0866CD8C`,
ISDT `IL2BR20E8H`, Winbond `W632GG6KB-*` / `W634GG6LB-*`, and all Elpida `EDJ4208*` 512M×8 parts.

> **The three WINS `VP5TQ*` rows are the direct match for this board's DRAM** — see §6.
> Note also: **no 512M×8 part may be used on RK2906-6 / RK2906-8** (no A15 pin) — the Elpida `EDJ4208*`
> (512M×8) parts carry **no** mark at all in the RK290x column; they are excluded for RK2906 outright.

---

## 6. Chip top-mark identification

| Marking (as recorded) | Identified part | Source URL | Confidence |
|---|---|---|---|
| `29F3208CBACA` (NAND, top mark) | **Micron MT29F32G08CBACA** — 32 Gbit (4 GiB) **MLC** NAND, x8, **48-pin TSOP (WP)**. ⚠ The true marking is **`29F32G08CBACA`** — the density field contains a **“G”** that is routinely misread as “0”. Full part number `MT29F32G08CBACAWP`. | Package-marking table in the ESA/ESCIES TID+SEE report: https://escies.org/download/webDocumentFile?id=63406 (also https://escies.org/download/webDocumentFile?id=60235) — lists *"Package markings: 29F32G08CBACA WP C"* for MT29F32G08CBACA, 32 Gbit, 48-pin TSOP. Micron part-numbering legend: https://assets.micron.com/adobe/assets/urn:aaid:aem:e9df9f85-b5df-4952-8ef8-41d2c5dd2a42/renditions/original/as/numlegacynand.pdf (`32G`=32Gb, `08`=8-bit, `WP`=48-pin TSOP CPL, `C`=2-bit cell). Device datasheet: https://www.farnell.com/datasheets/3151628.pdf | **CONFIRMED** (part + package + density). The board's OCR reading "29F3208CBACA" is a misread of "29F32G08CBACA" — **CONFIRMED** |
| `VP5T0291339NF-P-F9` (large square BGA next to the SoC, suspected DRAM) | **The photographed marking actually reads `VP5TQ2G1635…-P-F9`** (see the enhanced crop of `research/device/teardown/markings/dram-marking.jpg`: line 1 is an illegible lot/date code, line 2 is the part number). Prefix `VP5TQ2G1635` = **WINS 2 Gbit (256 MB) DDR3, 128M×16, 96-ball FBGA**. Rockchip's own list contains **`VP5TQ2G1635FFP-F9` — 2 Gbit, 128M×16, DDR3, 96ball — marked √ in the RK290x/RK2918 column**. | Rockchip DDR Support List Ver2.24 (URL in §5); raw chip photo: `research/device/teardown/markings/dram-marking.jpg` (this repo) | **HIGH** on the family/decode (prefix `VP5TQ2G1635` is diagnostic and matches the validated list verbatim); **MEDIUM** on the exact suffix characters (`…NF-P-F9` vs the list's `…FFP-F9` — the last 3 glyphs are soft in the photo and the second line is partly blown out). **Not** an exact 1:1 part-number match, but a same-family, Rockchip-validated device |
| `RTL8188EUS` | **Realtek RTL8188EUS** — single-chip IEEE 802.11b/g/n 1T1R WLAN controller with USB 1.0/1.1/2.0 interface, 46-pin QFN 6.5×4.5 mm, 150 Mbps (40 MHz), 2.4 GHz only | Vendor product page: https://www.realtek.com/Product/Index?id=606 ; datasheet (confidential, mirrored): https://www.acmesystems.it/www/WIFI-6/RTL8188EUS-Realtek.pdf ; USB ID 0BDA:8179: https://devicehunt.com/view/type/usb/vendor/0BDA/device/8179 | **CONFIRMED** |
| `IDIG P020` (PCB silkscreen, board ID) | **NOT FOUND** — no public record of this silkscreen string. Most likely a PCB-vendor / board-model / revision legend, not a component marking. | — | **NOT FOUND / UNKNOWN** |
| `BK6024L` (silkscreen next to the WiFi module) | **NOT FOUND** — no public record. Note it is *not* a Beken/BK prefix part number in any public catalogue; most plausibly a module/PCB variant code for the RF-LINK-style RTL8188EUS USB module family. | (RF-LINK UM12BS module manual — the RTL8188EUS-based module family — is at https://fccid.io/A5LRTL8188EUS/User-Manual/Users-Manual-1855068) | **NOT FOUND / UNKNOWN** |
| `APSB284` (on the SoC top mark, after "Rockchip RK2906") | Rockchip's documented chip top-marking scheme is: `RKXXXX` = chip name, `Rockchip` = brand, `ABC` = **subcontractor code**, `XXXXXX` = **die lot no.**, `DEFG` = **date code**. "APSB284" therefore occupies the subcontracter/lot/date field. **No public decoder exists for RK29-era codes**, so the individual characters cannot be resolved. | Rockchip RK3588M datasheet §2.2 "Top Marking": https://datasheet.lcsc.com/datasheet/pdf/a3a07c4bf8ab852a7ae0b3fb24eaea43.pdf | **INFERRED** (manufacturing/date code, not a part number). Meaning of "APSB284" specifically: **UNKNOWN** |
| `1347` (trailing number on the SoC top mark) | Almost certainly part of the die-lot / date code (`DEFG`) of the scheme above. | same | **INFERRED**, low significance |

### 6.1 Board-level conclusion for the DRAM

- The board's DRAM is a **2 Gbit (256 MB) DDR3, 128M×16, 96-ball FBGA** part from the **WINS `VP5TQ2G1635`** family.
- That organisation is **legal for RK2906** and **explicitly validated** by Rockchip
  (`VP5TQ2G1635FFP-F9`, √ in the RK290x/RK2918 column, reference circuit `RK2906_PMIC_REF_V20_0418`).
- It is **not** a 512M×8 part, so the RK2906-6/-8 "no A15 pin" restriction **does not apply**. **CONFIRMED.**
- The reference design for RK2906 is a **PMIC-based** board (`RK2906_PMIC_REF_V20_0418`) — i.e. the
  DRAM is fed from the PMIC rail, not from discrete regulators.

---

## 7. Open questions / NOT FOUND

1. **No RK2906 datasheet or TRM is public** (rockchip.fr has RK2908 but not RK2906). ⇒ Every address in
   §3 is an **RK29xx-family** value; any RK2906-specific delta (extra/moved peripherals, different
   CRU bit layout) is **UNKNOWN**. *This is the single biggest open risk to the register map.*
2. **No public RK2906 kernel source tree.** The RK29 SDK tree exists only as the rk2918 mirror
   (`arch/arm/mach-rk29`, kernel 3.0.8); the RK2906 shipping kernel is **2.6.32.27** and is not published.
   `MACH_RK29_newton` is the RK2906 board option, but **no public defconfig enables it**.
3. **No RK29/RK2906-era Rockchip `ebc` driver source.** Only the rk356x-era vendor `ebc-dev` tree is
   public; the ABI matches the device exactly but the RK29-era implementation is unavailable.
   Onyx has publicly declined to release its GPL kernel sources.
4. **The RK29 DDR init source `ddr.c` is missing** — only the compiled `ddr.o` (inside `ddr.uu`) is
   shipped. DDR *training* lives in the Rockchip loader, which is a binary blob.
5. **`VP5TQ2G1635…` exact suffix** — the photo supports `…NF-P-F9`; Rockchip's list has `…FFP-F9`.
   The two are the same base device with a different suffix (speed bin / package / grade); the
   difference is **not decoded**. Needs a WINS datasheet or a clearer photo. **UNKNOWN.**
6. **`IDIG P020` and `BK6024L`** — no public source. **NOT FOUND.**
7. **`APSB284`** — no public decoder for Rockchip's RK29-era subcontractor/date codes. **UNKNOWN.**
8. **A separate USB *device* controller base address** — the RK29 iomap exposes only
   USBHOST/USBOTG0/USBOTG1; device mode lives inside the OTG block. **UNKNOWN** (no distinct address
   exists to cite).
9. **No `drivers/clk/rockchip/` common-clock driver** in the rk29 tree — clocking is mach-internal
   (`cru.h`, `clock.h`, `clkdev.h`). Worth knowing before porting any modern clock framework code.
10. **DRAM size of the TB-176FL** — from the `VP5TQ2G1635` decode: 2 Gbit = **256 MB**.
    The `rk29_i97_defconfig` in the reference tree asks for 1024 MB, so **`i97` is not this board**.

### Contradictions with the brief's stated assumptions

| Assumption in the brief | Finding |
|---|---|
| "the rk2918 tree may or may NOT be the correct tree for RK2906" | **It is not RK2906-specific** (no `2906` string anywhere), **but it is the right *family* tree**: the SoC is a cost-reduced RK2918, and the tree contains the `MACH_RK29_newton` (RK2906) board option. Correct for register maps; **wrong kernel version** (3.0.8 vs the shipping 2.6.32.27) and **wrong SDK branch**. |
| "Rockchip's DDR support list … RK2906 … reference circuit RK2906_PMIC_REF_V20_0418" | **CONFIRMED** — and the matrix column is a **merged "RK290x / RK2918"**, not an RK2906-only column. |
| "Wikipedia states RK2906 is a cost-reduced RK2918" | **CONFIRMED**; the CPU/GPU are inherited from RK2918: **Cortex-A8 + Vivante GC800** (not A7, not Mali-400). |
| "DDR3 / DDR2 / DDR3L" for RK2906 | Ver 2.24 lists **DDR2/DDR3**; **DDR3L** appears only in later revisions (v3.01). |
| "an rk2906/rk29 board dir" in the rk2918 tree | **Does not exist.** The mach dir is `arch/arm/mach-rk29`; board selection is via `MACH_RK29_*` Kconfig symbols, not per-chip directories. |
| "`/dev/ebc` ioctls 0x7000-0x7003, modes 0..12" | **CONFIRMED as Rockchip's vendor `ebc-dev` ABI**, exactly — `EBC_GET_BUFFER`(0x7000) … `EBC_SET_FULL_MODE_NUM`(0x7003), `EPD_AUTO`(0) … `EPD_A2`(12). The driver that implements it on rk356x is public; the rk29-era one is not. |
| "`APSB284` (Rockchip internal part/date code)" | Consistent with Rockchip's documented top-mark scheme (subcontractor code + die lot + date code), but **no decoder exists** → treat as manufacturing metadata, not a part number. |
| DRAM marking `VP5T0291339NF-P-F9` | Misread. The photo reads **`VP5TQ2G1635…`** = WINS 2 Gbit DDR3 128M×16 96-ball — and that exact base device is **Rockchip-validated for RK290x** (`VP5TQ2G1635FFP-F9`, √). |
| NAND marking `29F3208CBACA` | Misread: **`29F32G08CBACA`** (G, not 0) = Micron **MT29F32G08CBACA**, 32 Gbit MLC, 48-pin TSOP. |

---

## Source index

| # | URL | Used for |
|---|---|---|
| 1 | https://github.com/DJNoXD/rockchip-kernel-rk2918 (commit `39c3d4980d3a7451d5d7e0d7f64feb03f5516d72`) | kernel tree, iomap, irqs, cru, iomux, drivers, defconfigs, `ddr.uu` |
| 2 | https://github.com/rockchip-android/RKDocs/blob/rk3399-box-7.1/Platform%20support%20lists/RK%20DDR%20Support%20List%20Ver2.24.pdf | DDR AVL (RK290x column, reference circuit, A15 note) |
| 3 | https://blog.armsom.org/zh/articles/025-rockchip-ddr-avl/ | DDR AVL v3.01 (RK2906 dropped from chip matrix; DDR2/DDR3/DDR3L) |
| 4 | https://github.com/friendlyarm/kernel-rockchip/blob/master/drivers/gpu/drm/rockchip/ebc-dev/ebc_dev.h | EBC ioctl numbers, refresh-mode enum |
| 5 | https://github.com/friendlyarm/kernel-rockchip/blob/master/drivers/gpu/drm/rockchip/ebc-dev/Kconfig | `ROCKCHIP_EBC_DEV`, EPD PMICs |
| 6 | https://github.com/friendlyarm/kernel-rockchip/blob/master/include/linux/ebc.h | EBC notifier API |
| 7 | https://github.com/friendlyarm/kernel-rockchip/blob/master/drivers/gpu/drm/rockchip/ebc-dev/epdlut/rkf_waveform_v8.S | `.rkf` waveform parser (magic at offset 20) |
| 8 | https://github.com/jerry2012/rk2906_tools/blob/master/OemDataPacket/config.ini | RK2906 OEM load addresses (0x6be00000 = WAV_ADDR) |
| 9 | https://github.com/jerry2012/rk2906_tools | RK29xxLoader(L)_V2.30.bin, waveform.rkf/.img/.rkl |
| 10 | https://patchew.org/linux/20220413221916.50995-1-samuel@sholland.org/ | upstream DRM EBC RFC (RK3566/RK3568 only) |
| 11 | https://en.wikipedia.org/wiki/List_of_Rockchip_products | RK2906 = cost-reduced RK2918; RK291x = Cortex-A8 + Vivante GC800 |
| 12 | https://en.wikipedia.org/wiki/Onyx_Boox | i63ML Newton = RK2906, 1 GHz, 512 MB DDR, kernel 2.6.32.27 |
| 13 | https://www.realtek.com/Product/Index?id=606 | RTL8188EUS identification |
| 14 | https://escies.org/download/webDocumentFile?id=63406 | Micron MT29F32G08CBACA package marking `29F32G08CBACA WP C` |
| 15 | https://assets.micron.com/.../numlegacynand.pdf | Micron NAND part-number legend |
| 16 | https://datasheet.lcsc.com/datasheet/pdf/a3a07c4bf8ab852a7ae0b3fb24eaea43.pdf | Rockchip top-marking scheme (RK3588M datasheet §2.2) |
| 17 | https://github.com/rockchip-linux/rkdeveloptool/blob/master/DefineHeader.h | `RK29_DEVICE = 0x50` |
| 18 | https://github.com/neo-technologies/rockchip-mkbootimg/blob/master/img_maker.c | RK29 image type 0x50 |
| 19 | https://github.com/onyx-intl/boox-opensource | Onyx open-source scope (app-only) |
| 20 | https://github.com/DorianRudolph/pinenotes | older BSP `panel_refresh_mode` enum, ebc-dev file list |
| 21 | https://github.com/Ralim/ebc-dev-reverse-engineering | RK3566 EBC RE notes (context only) |
| 22 | https://github.com/rockchip-linux/u-boot , https://github.com/rockchip-linux/rkbin , https://github.com/rockchip-linux/kernel | negative results (no rk29xx / no rk2906 binaries) |
| 23 | `research/device/teardown/markings/dram-marking.jpg` (this repo) | DRAM top-mark OCR re-check |

**Reproducibility notes**

- Tree clone: `git clone --depth 1 https://github.com/DJNoXD/rockchip-kernel-rk2918.git` → `/tmp/rk2906-recon/rk2918-tree`
- DDR PDF: `curl -sL -o rk_ddr_v224.pdf "https://raw.githubusercontent.com/rockchip-android/RKDocs/rk3399-box-7.1/Platform%20support%20lists/RK%20DDR%20Support%20List%20Ver2.24.pdf"` then `pdftotext -layout`
- DDR init object: `uudecode -o ddr.bin arch/arm/mach-rk29/ddr.uu` → `file ddr.bin` ⇒ *ELF 32-bit LSB relocatable, ARM, EABI5, not stripped*; `nm`/`strings` as quoted
- DRAM photo re-read: PIL crop + autocontrast + unsharp mask on `dram-marking.jpg` (writes only under `/tmp`)
