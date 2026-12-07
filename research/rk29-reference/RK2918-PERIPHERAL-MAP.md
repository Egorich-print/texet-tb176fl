# RK2918 peripheral address / IRQ map

> ⚠️ **Downgraded 2026-11-03 (teardown): the SoC on this board is an RK2906, not
> an RK2918.** The chip's top mark reads `Rockchip RK2906 APSB284 1347`, and the
> factory kernel's GPU is Vivante Galcore (RK2906's GC800) rather than RK2918's
> Mali-400 — see `research/device/TEARDOWN-EVIDENCE.md` §2.1. RK2906 and RK2918
> are **different dies**.
>
> What this means for everything below:
> * the EBC entries (base `0x10114000`, IRQ 47) remain the **strongest** evidence
>   available, because they were cross-checked against the *factory kernel's own
>   board data* — that is a device-side fact, independent of the tree;
> * every other address is **RK2918-flavoured**: correct for the RK2918 SDK tree,
>   unconfirmed for this board. It must be re-derived from an RK2906 source
>   (RK2906 TRM or an RK2906 kernel tree) before anything is written to a register
>   (ADR 0009 — the `rk2918` cargo feature stays compile-only and off).
>
> Two things changed on 2026-11-03 that matter for this map:
> * **No RK2906 TRM is published** (`E-099`), so "RK2906 = these addresses" stays an
>   inference from family identity. The RK2906 board in the RK29 SDK is
>   `MACH_RK29_newton` (the Onyx Boox i63ML Newton) — see
>   `research/device/RK2906-SOFTWARE-RECON.md` §2.2.
> * **`0x11000000` is not a UART.** In the IO map it is **SMC Bank0**. The UARTs
>   are in the APB window (physical `0x20000000`, 640 KiB): UART0 `0x20030000`,
>   **UART1 `0x20060000` (IRQ 67) = `ttyS1` = the factory console**, UART2
>   `0x20064000`, UART3 `0x20068000`. The repository's provisional constant was
>   corrected accordingly (`E-049`).

**Status:** 2026-10-31 (MISSION-002 P0.4) · extracted from the public
Rockchip RK2918 Linux 3.0.8 kernel tree, commit
`39c3d4980d3a7451d5d7e0d7f64feb03f5516d72` (read-only clone; regenerate by
re-running the extraction described in `research/eink/EPD-REVERSE-METHOD.md`
against a fresh clone).

Confidence legend:

* **VERIFIED** — the string/value is verbatim in the cited file line.
* **INFERRED** — derived from VERIFIED facts (macro evaluation, struct
  layout); the derivation is stated in place.

IRQ convention: `RK29XX_IRQ(x) = (x + 32)`
(`arch/arm/mach-rk29/include/mach/irqs.h:20`); all numeric IRQs below are
that arithmetic applied to verbatim defines.

Cross-checks against the factory kernel live in
`research/eink/EPD-ABI-AND-MODES.md` §6 (EBC base `0x10114000`, IRQ 47,
clock names) — the two sources agree everywhere they overlap.

---

## 1. Physical base addresses — arch/arm/mach-rk29/include/mach/rk29_iomap.h

Header IO-map comment block (rk29_iomap.h:21-35): `FEA00000 / 10100000 / 1200K` (CPU system AXI1), `FEC00000 / 10500000 / 16K` (NANDC), `FED00000 / 20000000 / 640K` (APB), `FEF00000 / 0 / 16K` (SRAM).

Virtual window bases: `RK29_ADDR_BASE0 = 0xFEA00000` (rk29_iomap.h:37), `RK29_ADDR_BASE1 = 0xFED00000` (rk29_iomap.h:38).

### 1a. Global / interconnect / memory

| Item | Value | Source (path:line) | Confidence |
|---|---|---|---|
| RK29_SDRAM_PHYS (DRAM base) | 0x60000000U | arch/arm/mach-rk29/include/mach/rk29_iomap.h:40 | VERIFIED |
| RK29_AXI1_PHYS (CPU L1 AXI interconnect, per header comment) | 0x10000000 | arch/arm/mach-rk29/include/mach/rk29_iomap.h:41 | VERIFIED |
| RK29_AXI0_PHYS (named "AXI0"; address equals GIC CPU interface) | 0x1012C000 | arch/arm/mach-rk29/include/mach/rk29_iomap.h:42 | VERIFIED |
| RK29_PERI_PHYS (peri system base) | 0x10140000 | arch/arm/mach-rk29/include/mach/rk29_iomap.h:43 | VERIFIED |
| RK29_CPU_AXI_BUS0_PHYS (CPU L2 AXI interconnect per comment) | 0x15000000 | arch/arm/mach-rk29/include/mach/rk29_iomap.h:83 | VERIFIED |
| RK29_PERI_AXI_BUS0_PHYS (peri AXI interconnect) | 0x10300000 | arch/arm/mach-rk29/include/mach/rk29_iomap.h:110 | VERIFIED |

### 1b. CPU system AXI 1 (0x10100000 region)

| Item | Value | Source (path:line) | Confidence |
|---|---|---|---|
| RK29_BOOTROM_PHYS / SIZE | 0x10100000 / SZ_16K (16 KiB) | arch/arm/mach-rk29/include/mach/rk29_iomap.h:46-47 | VERIFIED |
| RK29_VCODEC_PHYS / SIZE / BASE (virt) | 0x10104000 / SZ_16K / (BASE0+0x104000 = 0xFEA10400) | arch/arm/mach-rk29/include/mach/rk29_iomap.h:48-50 | VERIFIED (define); numeric virt INFERRED (arithmetic) |
| RK29_VIP_PHYS / SIZE / BASE | 0x10108000 / SZ_16K / 0xFEA10800 | arch/arm/mach-rk29/include/mach/rk29_iomap.h:51-53 | VERIFIED (define); numeric virt INFERRED |
| RK29_LCDC_PHYS / SIZE / BASE (LCD controller) | 0x1010C000 / SZ_16K / 0xFEA10C00 | arch/arm/mach-rk29/include/mach/rk29_iomap.h:54-56 | VERIFIED (define); numeric virt INFERRED |
| RK29_IPP_PHYS / SIZE / BASE (image post-processor) | 0x10110000 / SZ_16K / 0xFEA11000 | arch/arm/mach-rk29/include/mach/rk29_iomap.h:57-59 | VERIFIED (define); numeric virt INFERRED |
| RK29_EBC_PHYS / SIZE (e-book/e-ink controller) — **no EBC_BASE virtual define** | 0x10114000 / SZ_16K | arch/arm/mach-rk29/include/mach/rk29_iomap.h:60-61 | VERIFIED |
| RK29_I2S_8CH_PHYS / SIZE | 0x10118000 / SZ_16K | arch/arm/mach-rk29/include/mach/rk29_iomap.h:62-63 | VERIFIED |
| RK29_I2S_2CH_PHYS / SIZE / I2S0_BASE | 0x1011C000 / SZ_8K / (BASE0+0x11C000 = 0xFEA11C00) | arch/arm/mach-rk29/include/mach/rk29_iomap.h:64-66 | VERIFIED (define); numeric virt INFERRED |
| RK29_SPDIF_PHYS / SIZE | 0x1011E000 / SZ_8K | arch/arm/mach-rk29/include/mach/rk29_iomap.h:67-68 | VERIFIED |
| RK29_GPU_PHYS / SIZE / BASE | 0x10120000 / SZ_16K / 0xFEA12000 | arch/arm/mach-rk29/include/mach/rk29_iomap.h:69-71 | VERIFIED (define); numeric virt INFERRED |
| RK29_DDRC_PHYS / SIZE / BASE (DDR controller) | 0x10124000 / SZ_16K / 0xFEA12400 | arch/arm/mach-rk29/include/mach/rk29_iomap.h:72-74 | VERIFIED (define); numeric virt INFERRED |
| RK29_GICCPU_PHYS / SIZE / BASE (GIC CPU interface; no VIC on RK29) | 0x1012C000 / SZ_8K / 0xFEA12C00 | arch/arm/mach-rk29/include/mach/rk29_iomap.h:77-79 | VERIFIED (define); numeric virt INFERRED |
| RK29_GICPERI_PHYS / SIZE / BASE (GIC distributor) | 0x1012E000 / SZ_8K / 0xFEA12E00 | arch/arm/mach-rk29/include/mach/rk29_iomap.h:80-82 | VERIFIED (define); numeric virt INFERRED |

### 1c. Peri system (0x10140000+ region)

| Item | Value | Source (path:line) | Confidence |
|---|---|---|---|
| RK29_USBHOST_PHYS / SIZE (USB 2.0 host) | 0x10140000 / SZ_256K | arch/arm/mach-rk29/include/mach/rk29_iomap.h:86-87 | VERIFIED |
| RK29_USBOTG0_PHYS / SIZE | 0x10180000 / SZ_256K | arch/arm/mach-rk29/include/mach/rk29_iomap.h:88-89 | VERIFIED |
| RK29_USBOTG1_PHYS / SIZE | 0x101C0000 / SZ_256K | arch/arm/mach-rk29/include/mach/rk29_iomap.h:90-91 | VERIFIED |
| RK29_MAC_PHYS / SIZE (Ethernet MAC) | 0x10204000 / SZ_16K | arch/arm/mach-rk29/include/mach/rk29_iomap.h:92-93 | VERIFIED |
| RK29_HOSTIF_PHYS / SIZE (host interface) | 0x1020C000 / SZ_16K | arch/arm/mach-rk29/include/mach/rk29_iomap.h:94-95 | VERIFIED |
| RK29_HSADC_PHYS / SIZE (high-speed ADC / TS) | 0x10210000 / SZ_16K | arch/arm/mach-rk29/include/mach/rk29_iomap.h:96-97 | VERIFIED |
| RK29_SDMMC0_PHYS / SIZE | 0x10214000 / SZ_16K | arch/arm/mach-rk29/include/mach/rk29_iomap.h:98-99 | VERIFIED |
| RK29_SDMMC1_PHYS / SIZE | 0x10218000 / SZ_16K | arch/arm/mach-rk29/include/mach/rk29_iomap.h:100-101 | VERIFIED |
| RK29_EMMC_PHYS / SIZE | 0x1021C000 / SZ_16K | arch/arm/mach-rk29/include/mach/rk29_iomap.h:102-103 | VERIFIED |
| RK29_PIDF_PHYS (PID filter) — **no RK29_PIDF_SIZE** (EMMC_SIZE is re-defined on the next line instead) | 0x10220000 | arch/arm/mach-rk29/include/mach/rk29_iomap.h:104-105 | VERIFIED |
| RK29_ARBITER0_PHYS / SIZE | 0x10224000 / SZ_16K | arch/arm/mach-rk29/include/mach/rk29_iomap.h:106-107 | VERIFIED |
| RK29_ARBITER1_PHYS / SIZE | 0x10228000 / SZ_16K | arch/arm/mach-rk29/include/mach/rk29_iomap.h:108-109 | VERIFIED |

### 1d. NAND controller

| Item | Value | Source (path:line) | Confidence |
|---|---|---|---|
| RK29_NANDC_PHYS / SIZE | 0x10500000 / SZ_16K | arch/arm/mach-rk29/include/mach/rk29_iomap.h:112,114 | VERIFIED |
| RK29_NANDC_BASE (virtual; special-cased outside BASE0/BASE1 windows) | 0xFEC00000 | arch/arm/mach-rk29/include/mach/rk29_iomap.h:113 | VERIFIED |

### 1e. CPU AXI 1 APB (0x20000000 region; virtual window BASE1 = 0xFED00000)

| Item | Value | Source (path:line) | Confidence |
|---|---|---|---|
| RK29_CRU_PHYS / SIZE / BASE (clock & reset unit) | 0x20000000 / SZ_4K / BASE1 = 0xFED00000 | arch/arm/mach-rk29/include/mach/rk29_iomap.h:117-119 | VERIFIED (defines); BASE equality INFERRED (RK29_CRU_BASE is literally `RK29_ADDR_BASE1`) |
| RK29_PMU_PHYS / SIZE / BASE | 0x20004000 / SZ_4K / 0xFED04000 | arch/arm/mach-rk29/include/mach/rk29_iomap.h:120-122 | VERIFIED (define); numeric virt INFERRED |
| RK29_GRF_PHYS / SIZE / BASE (global reset/pads/iomux) | 0x20008000 / SZ_16K / 0xFED08000 | arch/arm/mach-rk29/include/mach/rk29_iomap.h:123-125 | VERIFIED (define); numeric virt INFERRED |
| RK29_RTC_PHYS / SIZE | 0x2000C000 / SZ_16K | arch/arm/mach-rk29/include/mach/rk29_iomap.h:126-127 | VERIFIED |
| RK29_EFUSE_PHYS / SIZE | 0x20010000 / SZ_16K | arch/arm/mach-rk29/include/mach/rk29_iomap.h:128-129 | VERIFIED |
| RK29_TZPC_PHYS / SIZE (trustzone PC) | 0x20014000 / SZ_16K | arch/arm/mach-rk29/include/mach/rk29_iomap.h:130-131 | VERIFIED |
| RK29_SDMAC0_PHYS / SIZE / BASE | 0x20018000 / SZ_16K / 0xFED18000 | arch/arm/mach-rk29/include/mach/rk29_iomap.h:132-134 | VERIFIED (define); numeric virt INFERRED |
| RK29_DMAC0_PHYS / SIZE / BASE | 0x2001C000 / SZ_16K / 0xFED1C000 | arch/arm/mach-rk29/include/mach/rk29_iomap.h:135-137 | VERIFIED (define); numeric virt INFERRED |
| RK29_DEBUG_PHYS / SIZE (debug/APB bridge) | 0x20024000 / SZ_16K | arch/arm/mach-rk29/include/mach/rk29_iomap.h:138-139 | VERIFIED |
| RK29_I2C0_PHYS / SIZE / BASE | 0x2002C000 / SZ_16K / 0xFED2C000 | arch/arm/mach-rk29/include/mach/rk29_iomap.h:140-142 | VERIFIED (define); numeric virt INFERRED |
| RK29_UART0_PHYS / SIZE | 0x20030000 / SZ_4K | arch/arm/mach-rk29/include/mach/rk29_iomap.h:143-144 | VERIFIED |
| RK29_GPIO0_PHYS / SIZE / BASE | 0x20034000 / SZ_16K / 0xFED34000 | arch/arm/mach-rk29/include/mach/rk29_iomap.h:145-147 | VERIFIED (define); numeric virt INFERRED |
| RK29_TIMER0_PHYS / SIZE / BASE | 0x20038000 / SZ_8K / 0xFED38000 | arch/arm/mach-rk29/include/mach/rk29_iomap.h:148-150 | VERIFIED (define); numeric virt INFERRED |
| RK29_TIMER1_PHYS / SIZE / BASE | 0x2003A000 / SZ_8K / 0xFED3A000 | arch/arm/mach-rk29/include/mach/rk29_iomap.h:151-153 | VERIFIED (define); numeric virt INFERRED |
| RK29_GPIO4_PHYS / SIZE / BASE | 0x2003C000 / SZ_8K / 0xFED3C000 | arch/arm/mach-rk29/include/mach/rk29_iomap.h:154-156 | VERIFIED (define); numeric virt INFERRED |
| RK29_GPIO6_PHYS / SIZE / BASE | 0x2003E000 / SZ_8K / 0xFED3E000 | arch/arm/mach-rk29/include/mach/rk29_iomap.h:157-159 | VERIFIED (define); numeric virt INFERRED |

### 1f. Peri system APB (0x20044000+ region)

| Item | Value | Source (path:line) | Confidence |
|---|---|---|---|
| RK29_TIMER2_PHYS / SIZE / BASE | 0x20044000 / SZ_16K / 0xFED44000 | arch/arm/mach-rk29/include/mach/rk29_iomap.h:162-164 | VERIFIED (define); numeric virt INFERRED |
| RK29_TIMER3_PHYS / SIZE / BASE | 0x20048000 / SZ_16K / 0xFED48000 | arch/arm/mach-rk29/include/mach/rk29_iomap.h:165-167 | VERIFIED (define); numeric virt INFERRED |
| RK29_WDT_PHYS / SIZE (watchdog) | 0x2004C000 / SZ_16K | arch/arm/mach-rk29/include/mach/rk29_iomap.h:168-169 | VERIFIED |
| RK29_PWM_PHYS / SIZE / BASE | 0x20050000 / SZ_16K / 0xFED50000 | arch/arm/mach-rk29/include/mach/rk29_iomap.h:170-172 | VERIFIED (define); numeric virt INFERRED |
| RK29_I2C1_PHYS / SIZE / BASE | 0x20054000 / SZ_16K / 0xFED54000 | arch/arm/mach-rk29/include/mach/rk29_iomap.h:173-175 | VERIFIED (define); numeric virt INFERRED |
| RK29_I2C2_PHYS / SIZE / BASE | 0x20058000 / SZ_16K / 0xFED58000 | arch/arm/mach-rk29/include/mach/rk29_iomap.h:176-178 | VERIFIED (define); numeric virt INFERRED |
| RK29_I2C3_PHYS / SIZE / BASE | 0x2005C000 / SZ_16K / 0xFED5C000 | arch/arm/mach-rk29/include/mach/rk29_iomap.h:179-181 | VERIFIED (define); numeric virt INFERRED |
| RK29_UART1_PHYS / SIZE / BASE | 0x20060000 / SZ_4K / 0xFED60000 | arch/arm/mach-rk29/include/mach/rk29_iomap.h:182-184 | VERIFIED (define); numeric virt INFERRED |
| RK29_UART2_PHYS / SIZE | 0x20064000 / SZ_4K (no UART2_BASE define) | arch/arm/mach-rk29/include/mach/rk29_iomap.h:185-186 | VERIFIED |
| RK29_UART3_PHYS / SIZE | 0x20068000 / SZ_4K (no UART3_BASE define) | arch/arm/mach-rk29/include/mach/rk29_iomap.h:187-188 | VERIFIED |
| RK29_TIMER2_SIZE (duplicate re-definition, same value) | SZ_16K | arch/arm/mach-rk29/include/mach/rk29_iomap.h:189 | VERIFIED |
| RK29_ADC_PHYS / SIZE (SARADC) | 0x2006C000 / SZ_16K | arch/arm/mach-rk29/include/mach/rk29_iomap.h:190-191 | VERIFIED |
| RK29_SPI0_PHYS / SIZE / BASE | 0x20070000 / SZ_16K / 0xFED70000 | arch/arm/mach-rk29/include/mach/rk29_iomap.h:192-194 | VERIFIED (define); numeric virt INFERRED |
| RK29_SPI1_PHYS / SIZE / BASE | 0x20074000 / SZ_16K / 0xFED74000 | arch/arm/mach-rk29/include/mach/rk29_iomap.h:195-197 | VERIFIED (define); numeric virt INFERRED |
| RK29_DMAC1_PHYS / SIZE / BASE | 0x20078000 / SZ_16K / 0xFED78000 | arch/arm/mach-rk29/include/mach/rk29_iomap.h:198-200 | VERIFIED (define); numeric virt INFERRED |
| RK29_SMC_PHYS / SIZE (static memory controller) | 0x2007C000 / SZ_16K | arch/arm/mach-rk29/include/mach/rk29_iomap.h:201-202 | VERIFIED |
| RK29_GPIO1_PHYS / SIZE / BASE | 0x20080000 / SZ_16K / 0xFED80000 | arch/arm/mach-rk29/include/mach/rk29_iomap.h:203-205 | VERIFIED (define); numeric virt INFERRED |
| RK29_GPIO2_PHYS / SIZE / BASE | 0x20084000 / SZ_16K / 0xFED84000 | arch/arm/mach-rk29/include/mach/rk29_iomap.h:206-208 | VERIFIED (define); numeric virt INFERRED |
| RK29_GPIO3_PHYS / SIZE / BASE | 0x20088000 / SZ_16K / 0xFED88000 | arch/arm/mach-rk29/include/mach/rk29_iomap.h:209-211 | VERIFIED (define); numeric virt INFERRED |
| RK29_GPIO5_PHYS / SIZE / BASE | 0x2008C000 / SZ_16K / 0xFED8C000 | arch/arm/mach-rk29/include/mach/rk29_iomap.h:212-214 | VERIFIED (define); numeric virt INFERRED |

Cross-check: LCDC resource wired in board file as `RK29_LCDC_PHYS` (mem) + `IRQ_LCDC` (irq) for platform device "rk29-fb" — arch/arm/mach-rk29/board-rk29-ddr3sdk.c:409-441.

---

## 2. IRQ numbers — arch/arm/mach-rk29/include/mach/irqs.h

Base formula: `#define RK29XX_IRQ(x) (x+32)` — arch/arm/mach-rk29/include/mach/irqs.h:20. All "= N" values below are that formula evaluated (arithmetic); the defines are verbatim.

| Item | Value | Source (path:line) | Confidence |
|---|---|---|---|
| RK29XX_IRQ formula | x+32 | arch/arm/mach-rk29/include/mach/irqs.h:20 | VERIFIED |
| IRQ_DMAC0_0 / _1 / _2 / _3 | RK29XX_IRQ(0..3) = 32/33/34/35 | arch/arm/mach-rk29/include/mach/irqs.h:22-25 | VERIFIED (define; numeric = formula) |
| IRQ_DMAC1_0..IRQ_DMAC1_4 | RK29XX_IRQ(4..8) = 36/37/38/39/40 | arch/arm/mach-rk29/include/mach/irqs.h:27-31 | VERIFIED (define; numeric = formula) |
| IRQ_GPU | RK29XX_IRQ(9) = 41 | arch/arm/mach-rk29/include/mach/irqs.h:33 | VERIFIED (define; numeric = formula) |
| **IRQ_VEPU** (VPU encoder) | RK29XX_IRQ(10) = 42 | arch/arm/mach-rk29/include/mach/irqs.h:34 | VERIFIED (define; numeric = formula) |
| **IRQ_VDPU** (VPU decoder) | RK29XX_IRQ(11) = 43 | arch/arm/mach-rk29/include/mach/irqs.h:35 | VERIFIED (define; numeric = formula) |
| IRQ_VIP | RK29XX_IRQ(12) = 44 | arch/arm/mach-rk29/include/mach/irqs.h:36 | VERIFIED (define; numeric = formula) |
| **IRQ_LCDC** | RK29XX_IRQ(13) = 45 | arch/arm/mach-rk29/include/mach/irqs.h:37 | VERIFIED (define; numeric = formula) |
| IRQ_IPP | RK29XX_IRQ(14) = 46 | arch/arm/mach-rk29/include/mach/irqs.h:38 | VERIFIED (define; numeric = formula) |
| **IRQ_EBC** (e-book controller) | RK29XX_IRQ(15) = 47 | arch/arm/mach-rk29/include/mach/irqs.h:39 | VERIFIED (define; numeric = formula) |
| IRQ_USB_OTG0 | RK29XX_IRQ(16) = 48 | arch/arm/mach-rk29/include/mach/irqs.h:40 | VERIFIED (define; numeric = formula) |
| IRQ_USB_OTG1 | RK29XX_IRQ(17) = 49 | arch/arm/mach-rk29/include/mach/irqs.h:41 | VERIFIED (define; numeric = formula) |
| IRQ_USB_HOST | RK29XX_IRQ(18) = 50 | arch/arm/mach-rk29/include/mach/irqs.h:42 | VERIFIED (define; numeric = formula) |
| IRQ_MAC | RK29XX_IRQ(19) = 51 | arch/arm/mach-rk29/include/mach/irqs.h:43 | VERIFIED (define; numeric = formula) |
| IRQ_HIF0 / IRQ_HIF1 | RK29XX_IRQ(20/21) = 52/53 | arch/arm/mach-rk29/include/mach/irqs.h:44-45 | VERIFIED (define; numeric = formula) |
| IRQ_HSADC_TSI | RK29XX_IRQ(22) = 54 | arch/arm/mach-rk29/include/mach/irqs.h:46 | VERIFIED (define; numeric = formula) |
| IRQ_SDMMC | RK29XX_IRQ(23) = 55 | arch/arm/mach-rk29/include/mach/irqs.h:47 | VERIFIED (define; numeric = formula) |
| IRQ_SDIO | RK29XX_IRQ(24) = 56 | arch/arm/mach-rk29/include/mach/irqs.h:48 | VERIFIED (define; numeric = formula) |
| IRQ_EMMC | RK29XX_IRQ(25) = 57 | arch/arm/mach-rk29/include/mach/irqs.h:49 | VERIFIED (define; numeric = formula) |
| IRQ_SARADC | RK29XX_IRQ(26) = 58 | arch/arm/mach-rk29/include/mach/irqs.h:50 | VERIFIED (define; numeric = formula) |
| **IRQ_NANDC** | RK29XX_IRQ(27) = 59 | arch/arm/mach-rk29/include/mach/irqs.h:51 | VERIFIED (define; numeric = formula) |
| IRQ_NANDC_RDY | RK29XX_IRQ(28) = 60 | arch/arm/mach-rk29/include/mach/irqs.h:52 | VERIFIED (define; numeric = formula) |
| IRQ_SMC | RK29XX_IRQ(29) = 61 | arch/arm/mach-rk29/include/mach/irqs.h:53 | VERIFIED (define; numeric = formula) |
| IRQ_PID_FILTER | RK29XX_IRQ(30) = 62 | arch/arm/mach-rk29/include/mach/irqs.h:54 | VERIFIED (define; numeric = formula) |
| IRQ_I2S_8CH | RK29XX_IRQ(31) = 63 | arch/arm/mach-rk29/include/mach/irqs.h:55 | VERIFIED (define; numeric = formula) |
| IRQ_I2S_2CH | RK29XX_IRQ(32) = 64 | arch/arm/mach-rk29/include/mach/irqs.h:56 | VERIFIED (define; numeric = formula) |
| IRQ_SPDIF | RK29XX_IRQ(33) = 65 | arch/arm/mach-rk29/include/mach/irqs.h:57 | VERIFIED (define; numeric = formula) |
| IRQ_UART0 | RK29XX_IRQ(34) = 66 | arch/arm/mach-rk29/include/mach/irqs.h:59 | VERIFIED (define; numeric = formula) |
| IRQ_UART1 | RK29XX_IRQ(35) = 67 | arch/arm/mach-rk29/include/mach/irqs.h:60 | VERIFIED (define; numeric = formula) |
| IRQ_UART2 | RK29XX_IRQ(36) = 68 | arch/arm/mach-rk29/include/mach/irqs.h:61 | VERIFIED (define; numeric = formula) |
| IRQ_UART3 | RK29XX_IRQ(37) = 69 | arch/arm/mach-rk29/include/mach/irqs.h:62 | VERIFIED (define; numeric = formula) |
| IRQ_SPI0 | RK29XX_IRQ(38) = 70 | arch/arm/mach-rk29/include/mach/irqs.h:64 | VERIFIED (define; numeric = formula) |
| IRQ_SPI1 | RK29XX_IRQ(39) = 71 | arch/arm/mach-rk29/include/mach/irqs.h:65 | VERIFIED (define; numeric = formula) |
| IRQ_I2C0 | RK29XX_IRQ(40) = 72 | arch/arm/mach-rk29/include/mach/irqs.h:67 | VERIFIED (define; numeric = formula) |
| IRQ_I2C1 | RK29XX_IRQ(41) = 73 | arch/arm/mach-rk29/include/mach/irqs.h:68 | VERIFIED (define; numeric = formula) |
| IRQ_I2C2 | RK29XX_IRQ(42) = 74 | arch/arm/mach-rk29/include/mach/irqs.h:69 | VERIFIED (define; numeric = formula) |
| IRQ_I2C3 | RK29XX_IRQ(43) = 75 | arch/arm/mach-rk29/include/mach/irqs.h:70 | VERIFIED (define; numeric = formula) |
| IRQ_TIMER0 | RK29XX_IRQ(44) = 76 | arch/arm/mach-rk29/include/mach/irqs.h:72 | VERIFIED (define; numeric = formula) |
| IRQ_TIMER1 | RK29XX_IRQ(45) = 77 | arch/arm/mach-rk29/include/mach/irqs.h:73 | VERIFIED (define; numeric = formula) |
| IRQ_TIMER2 | RK29XX_IRQ(46) = 78 | arch/arm/mach-rk29/include/mach/irqs.h:74 | VERIFIED (define; numeric = formula) |
| IRQ_TIMER3 | RK29XX_IRQ(47) = 79 | arch/arm/mach-rk29/include/mach/irqs.h:75 | VERIFIED (define; numeric = formula) |
| IRQ_PWM0 / IRQ_PWM1 / IRQ_PWM2 / IRQ_PWM3 | RK29XX_IRQ(48..51) = 80/81/82/83 | arch/arm/mach-rk29/include/mach/irqs.h:77-80 | VERIFIED (define; numeric = formula) |
| IRQ_WDT | RK29XX_IRQ(52) = 84 | arch/arm/mach-rk29/include/mach/irqs.h:82 | VERIFIED (define; numeric = formula) |
| IRQ_RTC | RK29XX_IRQ(53) = 85 | arch/arm/mach-rk29/include/mach/irqs.h:83 | VERIFIED (define; numeric = formula) |
| IRQ_PMU | RK29XX_IRQ(54) = 86 | arch/arm/mach-rk29/include/mach/irqs.h:84 | VERIFIED (define; numeric = formula) |
| IRQ_GPIO0 | RK29XX_IRQ(55) = 87 | arch/arm/mach-rk29/include/mach/irqs.h:86 | VERIFIED (define; numeric = formula) |
| IRQ_GPIO1 | RK29XX_IRQ(56) = 88 | arch/arm/mach-rk29/include/mach/irqs.h:87 | VERIFIED (define; numeric = formula) |
| IRQ_GPIO2 | RK29XX_IRQ(57) = 89 | arch/arm/mach-rk29/include/mach/irqs.h:88 | VERIFIED (define; numeric = formula) |
| IRQ_GPIO3 | RK29XX_IRQ(58) = 90 | arch/arm/mach-rk29/include/mach/irqs.h:89 | VERIFIED (define; numeric = formula) |
| IRQ_GPIO4 | RK29XX_IRQ(59) = 91 | arch/arm/mach-rk29/include/mach/irqs.h:90 | VERIFIED (define; numeric = formula) |
| IRQ_GPIO5 | RK29XX_IRQ(60) = 92 | arch/arm/mach-rk29/include/mach/irqs.h:91 | VERIFIED (define; numeric = formula) |
| IRQ_GPIO6 | RK29XX_IRQ(61) = 93 | arch/arm/mach-rk29/include/mach/irqs.h:92 | VERIFIED (define; numeric = formula) |
| IRQ_USB_AHB_ARB | RK29XX_IRQ(62) = 94 | arch/arm/mach-rk29/include/mach/irqs.h:94 | VERIFIED (define; numeric = formula) |
| IRQ_PERI_AHB_ARB | RK29XX_IRQ(63) = 95 | arch/arm/mach-rk29/include/mach/irqs.h:95 | VERIFIED (define; numeric = formula) |
| IRQ_A8IRQ0 / IRQ_A8IRQ1 / IRQ_A8IRQ2 / IRQ_A8IRQ3 | RK29XX_IRQ(64..67) = 96/97/98/99 | arch/arm/mach-rk29/include/mach/irqs.h:96-99 | VERIFIED (define; numeric = formula) |
| NR_AIC_IRQS | (IRQ_A8IRQ3+1) = 100 | arch/arm/mach-rk29/include/mach/irqs.h:101 | VERIFIED (define); numeric INFERRED |
| NR_GPIO_IRQS | (7*32) = 224 | arch/arm/mach-rk29/include/mach/irqs.h:102 | VERIFIED (define); numeric INFERRED |
| NR_BOARD_IRQS | 64 | arch/arm/mach-rk29/include/mach/irqs.h:103 | VERIFIED |
| NR_IRQS | NR_AIC_IRQS + NR_GPIO_IRQS + NR_BOARD_IRQS = 388 | arch/arm/mach-rk29/include/mach/irqs.h:104 | VERIFIED (define); numeric INFERRED |

Timer roles (cross-check from driver): TIMER2 = kernel clock-event device (`IRQ_NR_TIMER_CLKEVT IRQ_TIMER2`, timer.c:64), TIMER3 = clocksource (`IRQ_NR_TIMER_CLKSRC IRQ_TIMER3`, timer.c:68); register access via `RK29_TIMER2_BASE + 0x4000 * (n - 2) + offset` (timer.c:40,47).

---

## 3. Board config — arch/arm/mach-rk29/Kconfig

| Item | Value | Source (path:line) | Confidence |
|---|---|---|---|
| RK29_MEM_SIZE_M (DDR size, MB) — default | 512 | arch/arm/mach-rk29/Kconfig:158-160 | VERIFIED |
| DDR_SDRAM_FREQ (MHz) — default | 400 | arch/arm/mach-rk29/Kconfig:162-164 | VERIFIED |
| DDR type choice — default | DDR_TYPE_DDR3_DEFAULT | arch/arm/mach-rk29/Kconfig:76-78, 153-154 | VERIFIED |
| DDR_TYPE_* options | DDRII, LPDDR ("mobile DDR"), DDR3-800D…DDR3-2133N (24 speed grades) | arch/arm/mach-rk29/Kconfig:80-154 | VERIFIED |
| Board choices (10 boards; **no Texet/TB176FL board in-tree**) | MACH_RK29SDK (default), MACH_RK29SDK_DDR3, MACH_RK29_K97, MACH_RK29FIH, MACH_RK29_PHONESDK, MACH_RK29_A22, MACH_RK29_TD8801_V2, MACH_RK29_PHONEPADSDK, MACH_RK29_newton, MACH_RK29_PHONE_Z5 | arch/arm/mach-rk29/Kconfig:3-68 | VERIFIED |
| RK29_NEWTON_CLOCK ("newton 1.2G cpu clock support") | bool, depends MACH_RK29_newton | arch/arm/mach-rk29/Kconfig:70-74 | VERIFIED |
| RK29_VPU (VPU service driver) — default | y | arch/arm/mach-rk29/Kconfig:179-182 | VERIFIED |
| DDR_FREQ (enable DDR freq scaling) / DDR_RECONFIG | bool flags (default n) | arch/arm/mach-rk29/Kconfig:166-171 | VERIFIED |
| RK29_LAST_LOG — default | y | arch/arm/mach-rk29/Kconfig:199-204 | VERIFIED |
| RK29_PWM_INSRAM (PWM in SRAM, for RK29_PWM_REGULATOR) — default | y | arch/arm/mach-rk29/Kconfig:236-239 | VERIFIED |
| RK29_CLK_SWITCH_TO_32K, RK29_GPIO_SUSPEND, RK29_NEON_POWERDOMAIN_SET, RK29_WORKING_POWER_MANAGEMENT, RK29_CHARGE_EARLYSUSPEND | PM options, all default n | arch/arm/mach-rk29/Kconfig:206-235 | VERIFIED |

## 3b. Boot addresses — arch/arm/mach-rk29/Makefile.boot

| Item | Value | Source (path:line) | Confidence |
|---|---|---|---|
| zreladdr-y (kernel load address) | 0x60408000 | arch/arm/mach-rk29/Makefile.boot:1 | VERIFIED |
| params_phys-y (ATAGs) | 0x60088000 | arch/arm/mach-rk29/Makefile.boot:2 | VERIFIED |
| initrd_phys-y | 0x60800000 | arch/arm/mach-rk29/Makefile.boot:3 | VERIFIED |

(DRAM base 0x60000000 matches RK29_SDRAM_PHYS, rk29_iomap.h:40.)

---

## 4. Clock tree facts readable in source (cpufreq.c + headers; clock.c is a closed blob)

**Important:** `arch/arm/mach-rk29/clock.c` does NOT exist in this tree. The Makefile builds `clock.o` (arch/arm/mach-rk29/Makefile:1) but only `clock.uu` (uuencoded blob) is present, alongside `ddr.uu`, `vpu_mem.uu`, `vpu_service.uu`. The clock tree implementation is closed; only the following facts are readable:

| Item | Value | Source (path:line) | Confidence |
|---|---|---|---|
| CPU freq table (kHz / uV pairs), default | 204000/1.20V, 300000/1.20V, 408000/1.20V, 600000/1.20V, 816000/1.20V (must stay enabled — "SLEEP_FREQ"), 1008000/1.25V, 1104000/1.30V, 1176000/1.40V, 1200000/1.40V | arch/arm/mach-rk29/cpufreq.c:33-53 | VERIFIED |
| ARM clock lookup name | "arm_pll" (`clk_get(NULL, "arm_pll")`) | arch/arm/mach-rk29/cpufreq.c:591 | VERIFIED |
| DDR clock lookup name | "ddr" | arch/arm/mach-rk29/cpufreq.c:599 | VERIFIED |
| GPU / VPU clock lookup names | "gpu", "vpu" (registered only when limit_max_freq > 1008000) | arch/arm/mach-rk29/cpufreq.c:636-637 | VERIFIED |
| Core regulator name | "vcore" | arch/arm/mach-rk29/cpufreq.c:609 | VERIFIED |
| cpufreq transition latency | 40 us (`40 * NSEC_PER_USEC`) | arch/arm/mach-rk29/cpufreq.c:621 | VERIFIED |
| LIMIT_AVG_VOLTAGE (suspend avg limit) | 1200000 uV (1.4 V without CONFIG_REGULATOR) | arch/arm/mach-rk29/cpufreq.c:81-84 | VERIFIED |
| LIMIT_AVG_FREQ | 816 MHz (816000 kHz) | arch/arm/mach-rk29/cpufreq.c:95 | VERIFIED |
| Temp-limit coefficients (TEMP_COEFF_408..1200) | -325 / -202 / -78 / +325 / +1300 | arch/arm/mach-rk29/cpufreq.c:209-213 | VERIFIED |
| GPU low-rate threshold for thermal limiting | 300 MHz | arch/arm/mach-rk29/cpufreq.c:204 | VERIFIED |
| FB display events that throttle ACLK | RK29FB_EVENT_HDMI_ON/OFF, RK29FB_EVENT_FB1_ON/OFF | arch/arm/mach-rk29/cpufreq.c:559-571; drivers/video/rk29_fb.h:459-462 | VERIFIED |
| CRU register offsets | APLL_CON 0x00, DPLL_CON 0x04, CPLL_CON 0x08, GPLL_CON 0x0C, MODE_CON 0x10, CLKSEL0..17_CON 0x14-0x58, CLKGATE0-3_CON 0x5C-0x68, SOFTRST0-2_CON 0x6C-0x74 (relative to RK29_CRU_BASE = 0xFED00000) | arch/arm/mach-rk29/include/mach/cru.h:269-298 | VERIFIED |
| CRU PLL formula macros | PLL_CLKR(i) i-1<<10, PLL_CLKF(i) i-1<<3, PLL_CLKOD(i) i&3<<1; NO = /1 /2 /4 /8; PLL_PD bit15, BYPASS bit0 | arch/arm/mach-rk29/include/mach/cru.h:248-266 | VERIFIED |
| CRU MODE bits | CPU/GENERAL/CODEC/DDR mode fields: SLOW=0, NORMAL=1, SLOW27=2 (2-bit fields at bits 0/2/4/6) | arch/arm/mach-rk29/include/mach/cru.h:227-245 | VERIFIED |
| PLL count | 4 PLLs: APLL (ARM) 0x00, DPLL (DDR) 0x04, **CPLL (codec) 0x08**, **GPLL (general) 0x0C** — from CON register names, roles checked against the factory binary | arch/arm/mach-rk29/include/mach/cru.h:269-272; `general_pll` rate function reads `CRU + 0x0C` (file `0x35198`), `codec_pll` reads `CRU + 0x08` (file `0x351F4`) | VERIFIED (names and roles; the earlier "CPLL = general, GPLL = codec" note was INFERRED from the names and is wrong) |
| 4 PLL sources implied by mode bits | CPU / GENERAL / CODEC / DDR | arch/arm/mach-rk29/include/mach/cru.h:227-245 | VERIFIED |
| Clock gates of note (EBC/EPD relevant) | CLK_GATE_HCLK_EBOOK, CLK_GATE_DCLK_EBOOK (enum cru_clk_gate, CRU CLK GATE 3 block starting at CLK_GATE_ACLK_LCDC = 96) | arch/arm/mach-rk29/include/mach/cru.h:115-123 | VERIFIED (names via enum) |
| Soft reset of EBC | SOFT_RST_EBC (enum cru_soft_reset, block starting at 64) | arch/arm/mach-rk29/include/mach/cru.h:202-206 | VERIFIED |
| Delay-loop calibration constants | LOOPS_PER_USEC 13, LOOPS_PER_MSEC 12000 | arch/arm/mach-rk29/include/mach/cru.h:306-307 | VERIFIED |
| CRU accessors | `cru_readl(offset)` / `cru_writel(v, offset)` on RK29_CRU_BASE; `cru_clkgate3_con_mirror`, `cru_set_soft_reset()` | arch/arm/mach-rk29/include/mach/cru.h:300-304 | VERIFIED |
| Full gate enumeration | enum cru_clk_gate: 0-31 (CPU block: core, GIC, INTMEM, ROM, I2S0/1, SPDIF, DDR PHY/REG/CPU, EFUSE, TZPC, TIMER0, GPIO0, UART0, I2C0, DEBUG, TPIU, RTC, PMU, GRF), 32+ (peri: SMC, NANDC, HSADC, MMC0/1, EMMC, USBOTG0/1+PHYs, UHOST, PID_FILTER, MAC, HIF), 64+ (UART1-3, TIMER1-3, GPIO1-6, I2C1-3, SPI0/1, WDT, SARADC, PWM, VIP), 96+ (LCDC ACLK/HCLK/DCLK, IPP, EBOOK HCLK/DCLK, disp matrix, VEPU, VDPU, GPU, VCODEC ports) | arch/arm/mach-rk29/include/mach/cru.h:19-139 | VERIFIED |

---

## 5. NAND controller (NANDC) — driver drivers/mtd/nand/rk29_nand.c + mach/rk29_nand.h

Driver filename: **`drivers/mtd/nand/rk29_nand.c`** (there is no rk29_nand_base.c in this tree). Register layout is in `arch/arm/mach-rk29/include/mach/rk29_nand.h`.

### 5a. Controller register map (struct tagNANDC, member order verbatim; numeric offsets derived from layout)

| Item | Value | Source (path:line) | Confidence |
|---|---|---|---|
| FMCTL (flash control) | offset 0x00 (first member) | arch/arm/mach-rk29/include/mach/rk29_nand.h:87 | VERIFIED (member); offset INFERRED from struct layout |
| FMWAIT (timing) | offset 0x04 | arch/arm/mach-rk29/include/mach/rk29_nand.h:88 | VERIFIED (member); offset INFERRED |
| FLCTL (transfer control) | offset 0x08 | arch/arm/mach-rk29/include/mach/rk29_nand.h:89 | VERIFIED (member); offset INFERRED |
| BCHCTL (BCH control) | offset 0x0C | arch/arm/mach-rk29/include/mach/rk29_nand.h:90 | VERIFIED (member); offset INFERRED |
| MTRANS_CFG / MTRANS_SADDR0 / MTRANS_SADDR1 / MTRANS_STAT | offsets 0x10 / 0x14 / 0x18 / 0x1C | arch/arm/mach-rk29/include/mach/rk29_nand.h:91-94 | VERIFIED (members); offsets INFERRED |
| BCHST[8] (BCH status x8) | offsets 0x20-0x3C | arch/arm/mach-rk29/include/mach/rk29_nand.h:96 | VERIFIED (member); offsets INFERRED |
| NANDC_VER (version register) | offset 0x160 | arch/arm/mach-rk29/include/mach/rk29_nand.h:98 (positioned after FLR1[(0x160-0x40)/4]) | VERIFIED (member + filler math); offset INFERRED (arithmetic) |
| spare[] (NANDC SRAM spare/OOB area, 0x800 bytes) | offset 0x200 | arch/arm/mach-rk29/include/mach/rk29_nand.h:100 (after FLR2 filler ending at 0x200) | VERIFIED (member + filler math); offset INFERRED |
| chip[8] (per-CS command ports: data/addr/cmd) | offsets 0xE00-0x15FF, 0x100 bytes per chip (data +0x00, addr +0x04, cmd +0x08) | arch/arm/mach-rk29/include/mach/rk29_nand.h:76-82, 102 | VERIFIED (struct CHIP_IF + filler math); offsets INFERRED |
| buf[] (NANDC SRAM data area, 0x800 bytes = one 2 KiB page) | offset 0x1600 | arch/arm/mach-rk29/include/mach/rk29_nand.h:103 | VERIFIED (member); offset INFERRED |

### 5b. Register bit definitions (all verbatim)

| Item | Value | Source (path:line) | Confidence |
|---|---|---|---|
| BCHCTL bits | BCH_WR 0x0002, BCH_RST 0x0001 | arch/arm/mach-rk29/include/mach/rk29_nand.h:23-24 | VERIFIED |
| FLCTL bits | FL_RDY 1<<20, FL_LBA_EN 1<<11, FL_COR_EN 1<<10, FL_INT_EN 1<<9, FL_INTCLR 1<<8, FL_STMOD 1<<7, FL_TRCNT 3<<5, FL_STADDR 1<<4, FL_BYPASS 1<<3, FL_START 1<<2, FL_RDN 1<<1, FL_RST 1<<0 | arch/arm/mach-rk29/include/mach/rk29_nand.h:26-37 | VERIFIED |
| FMCTL bits | FMC_WP 1<<8, FMC_FRDY 1<<9, FMC_FRDY_INT_EN 1<<10, FMC_FRDY_INT_CLR 1<<11, FMC_WIDTH_16 1<<12; chip-select = bits 0-7 (`FMCTL |= 0x1<<chip`) | arch/arm/mach-rk29/include/mach/rk29_nand.h:39-43; drivers/mtd/nand/rk29_nand.c:582-587 | VERIFIED |
| FMWAIT fields | FMW_RWCS_OFFSET 0, FMW_RWPW_OFFSET 5, FMW_RDY 1<<11, FMW_CSRW_OFFSET 12, FMW_DLY_OFFSET 24 | arch/arm/mach-rk29/include/mach/rk29_nand.h:45-49 | VERIFIED |
| Data / addr / cmd access pattern | cmd written to chip[cs].cmd, column/page to chip[cs].addr, data read/written via chip[cs].data (READID path) and via NANDC SRAM `buf`/`spare` for page data (memcpy of 0x400-byte chunks) | drivers/mtd/nand/rk29_nand.c:603, 621-622, 650, 661, 696, 721-742 | VERIFIED |
| Ready/busy polling | FMCTL & FMC_FRDY; BCH done = BCHST[0] bit1; FL done = FLCTL & FL_RDY | drivers/mtd/nand/rk29_nand.c:111, 148, 164 | VERIFIED |
| BCH status semantics (driver's usage) | BCHST[0] bit0 = ECC result flag, bit1 = BCH done, bit2 = uncorrectable FAIL; bitcorr count = (BCHST[0]>>3)&0x1F, >= 12 triggers block refresh | drivers/mtd/nand/rk29_nand.c:551-569 | VERIFIED (as coded; exact bit naming is driver convention) |

### 5c. ECC layout

| Item | Value | Source (path:line) | Confidence |
|---|---|---|---|
| HW ECC (pdata->hw_ecc) | ecc.size = 1024, ecc.bytes = 28, layout `nand_hw_eccoob_16` | drivers/mtd/nand/rk29_nand.c:1291-1302 | VERIFIED |
| nand_hw_eccoob_16 | eccbytes 28, eccpos = OOB bytes 4..31, oobfree = {0,4} | drivers/mtd/nand/rk29_nand.c:90-95 | VERIFIED |
| SW ECC fallback | ecc.size = 256, ecc.bytes = 3, layout `nand_sw_eccoob_8`, mode NAND_ECC_SOFT | drivers/mtd/nand/rk29_nand.c:1304-1307 | VERIFIED |
| nand_sw_eccoob_8 | eccbytes 48, eccpos = OOB bytes 8..55, oobfree = {0,8},{56,72} | drivers/mtd/nand/rk29_nand.c:82-87 | VERIFIED |
| ECC code source for calculate_ecc | read from `pRK29NC->spare[i+1]` (7 words = 28 bytes) | drivers/mtd/nand/rk29_nand.c:858-868 | VERIFIED |

### 5d. Probe / misc behavior

| Item | Value | Source (path:line) | Confidence |
|---|---|---|---|
| Chip-selects used | `nand_scan(mtd, 1)` active; commented-out `nand_scan(mtd, 8)` — comment: "rk29 nandc support max 8 cs" | drivers/mtd/nand/rk29_nand.c:1345-1348 | VERIFIED |
| ID bytes read at probe | maf_id, dev_id, ext_id3, ext_id4 (4 bytes via READID); `accesstime = ext_id4 & 0x88` (read but then overridden) | drivers/mtd/nand/rk29_nand.c:1322-1328 | VERIFIED |
| Fixed access time used for timing calc | 50 ns ("almost all nand flash access time is 25ns, so need to fix accesstime to 40 ns" — comment says 40, code sets 50) | drivers/mtd/nand/rk29_nand.c:1163-1164 | VERIFIED |
| Clock | `clk_get(NULL, "nandc")` | drivers/mtd/nand/rk29_nand.c:1312 | VERIFIED |
| Platform driver name | "rk29-nand" | drivers/mtd/nand/rk29_nand.c:1464 | VERIFIED |
| BBT | options |= NAND_USE_FLASH_BBT; RK29_RESERVE_BLOCK_NUM = 5 reserve blocks (patched into include/linux/mtd/nand.h) | drivers/mtd/nand/rk29_nand.c:1276; include/linux/mtd/nand.h:52 | VERIFIED |
| Refresh/swap magic markers | OOB tag "RKFG"; flag page magic "RK2918" + 'SW' swap-block marker with 16-bit block number | drivers/mtd/nand/rk29_nand.c:290-293, 338-340, 392, 448-463 | VERIFIED |
| **Chip-vendor tables (Hynix/Samsung/Micron/Toshiba) / read-retry tables** | **NONE — no matches** for hynix/samsung/micron/toshiba/retry anywhere in rk29_nand.c (tree-wide grep, case-insensitive) | drivers/mtd/nand/rk29_nand.c (absence verified by grep, exit=1) | VERIFIED (absence) |
| Legacy leftover | `#ifdef CONFIG_DM9000_USE_NAND_CONTROL` block references undefined `RK2818_NANDC_BASE` (rk2818 copy-paste leftover) | drivers/mtd/nand/rk29_nand.c:1485-1512 | VERIFIED (references undefined macro) |

---

## 6. LCDC (display controller) — drivers/video/rk29_fb.c + drivers/video/rk29_fb.h

The fb driver maps the LCDC via `ioremap(res->start)` and accesses registers as `inf->preg = (LCDC_REG*)reg_vir_base` using the struct member names below — no raw offset writes in the .c (drivers/video/rk29_fb.c:3235, 3242; access macros at rk29_fb.c:115-121).

### 6a. LCDC register map (struct tagLCDC_REG — offset comments are verbatim in the header)

| Item | Offset | Source (path:line) | Confidence |
|---|---|---|---|
| SYS_CONFIG | 0x00 | drivers/video/rk29_fb.h:400 | VERIFIED (commented offset) |
| SWAP_CTRL | 0x04 | drivers/video/rk29_fb.h:401 | VERIFIED |
| MCU_TIMING_CTRL | 0x08 | drivers/video/rk29_fb.h:402 | VERIFIED |
| BLEND_CTRL | 0x0C | drivers/video/rk29_fb.h:403 | VERIFIED |
| WIN0_COLOR_KEY_CTRL / WIN1_COLOR_KEY_CTRL | 0x10 / 0x14 | drivers/video/rk29_fb.h:404-405 | VERIFIED |
| WIN2_VIR | 0x18 | drivers/video/rk29_fb.h:406 | VERIFIED |
| DSP_CTRL0 / DSP_CTRL1 | 0x1C / 0x20 | drivers/video/rk29_fb.h:407-408 | VERIFIED |
| INT_STATUS | 0x24 | drivers/video/rk29_fb.h:409 | VERIFIED |
| WIN0_VIR / WIN0_YRGB_MST / WIN0_CBR_MST / WIN0_ACT_INFO / WIN0_DSP_ST / WIN0_DSP_INFO | 0x28 / 0x2C / 0x30 / 0x34 / 0x38 / 0x3C | drivers/video/rk29_fb.h:410-415 | VERIFIED |
| WIN1_VIR / WIN1_YRGB_MST / WIN1_DSP_INFO / WIN1_DSP_ST | 0x40 / 0x44 / 0x48 / 0x4C | drivers/video/rk29_fb.h:416-419 | VERIFIED |
| WIN2_MST / WIN2_DSP_INFO / WIN2_DSP_ST | 0x50 / 0x54 / 0x58 | drivers/video/rk29_fb.h:420-422 | VERIFIED |
| HWC_MST / HWC_DSP_ST / HWC_COLOR_LUT0-2 | 0x5C / 0x60 / 0x64-0x6C | drivers/video/rk29_fb.h:423-427 | VERIFIED |
| DSP_HTOTAL_HS_END / DSP_HACT_ST_END / DSP_VTOTAL_VS_END / DSP_VACT_ST_END | 0x70 / 0x74 / 0x78 / 0x7C | drivers/video/rk29_fb.h:428-431 | VERIFIED |
| DSP_VS_ST_END_F1 / DSP_VACT_ST_END_F1 (interlace F1) | 0x80 / 0x84 | drivers/video/rk29_fb.h:432-433 | VERIFIED |
| WIN0_SCL_FACTOR_YRGB / WIN0_SCL_FACTOR_CBR / WIN0_SCL_OFFSET | 0x88 / 0x8C / 0x90 | drivers/video/rk29_fb.h:434-436 | VERIFIED |
| FIFO_WATER_MARK / AXI_MS_ID | 0x94 / 0x98 | drivers/video/rk29_fb.h:437-438 | VERIFIED |
| REG_CFG_DONE (shadow-reg commit trigger) | 0xA0 | drivers/video/rk29_fb.h:440 | VERIFIED |
| MCU_BYPASS_WPORT / MCU_BYPASS_RPORT (MCU-panel i8080 bypass ports) | 0x100 / 0x200 | drivers/video/rk29_fb.h:442-444 | VERIFIED |

### 6b. Registers actually written by rk29_fb.c (distinct names found in LcdWrReg/LcdSetBit/LcdClrBit/LcdMskReg/LcdReadBit call sites)

SYS_CONFIG (26 call sites), REG_CFG_DONE (24), MCU_TIMING_CTRL (13), DSP_CTRL0 (13), SWAP_CTRL (8), DSP_CTRL1 (8), WIN0_YRGB_MST (4), WIN0_CBR_MST (4), WIN0_DSP_ST (3), WIN0_DSP_INFO (3), WIN1_YRGB_MST (2), WIN1_COLOR_KEY_CTRL (2), MCU_BYPASS_WPORT (2), INT_STATUS (2), HWC_MST (2), HWC_DSP_ST (2), HWC_COLOR_LUT0/LUT2 (2 each), BLEND_CTRL (2), WIN1_VIR, WIN1_DSP_ST, WIN1_DSP_INFO, WIN0_VIR, WIN0_SCL_FACTOR_YRGB, WIN0_SCL_FACTOR_CBR, WIN0_COLOR_KEY_CTRL, WIN0_ACT_INFO, FIFO_WATER_MARK, DSP_HTOTAL_HS_END, DSP_HACT_ST_END, DSP_VTOTAL_VS_END, DSP_VACT_ST_END, DSP_VS_ST_END_F1, DSP_VACT_ST_END_F1, AXI_MS_ID — each 1 call site.
Source: drivers/video/rk29_fb.c:115-121 (macros) + call sites (grep-derived census). Confidence: VERIFIED (call sites read directly; census via grep over the file).

Note: one call site references `DSP_CTRL_REG1` with `m_BLACK_OUT` — commented out, and no such member exists in the struct (drivers/video/rk29_fb.c:2914).

### 6c. ioctl command numbers (drivers/video/rk29_fb.h)

| Item | Value | Source (path:line) | Confidence |
|---|---|---|---|
| FB0_IOCTL_STOP_TIMER_FLUSH | 0x6001 | drivers/video/rk29_fb.h:371 | VERIFIED |
| FB0_IOCTL_SET_PANEL | 0x6002 | drivers/video/rk29_fb.h:372 | VERIFIED |
| FB0_IOCTL_SET_BUF (only with CONFIG_FB_WIMO/FB_WIMO_FLAG) | 0x6017 | drivers/video/rk29_fb.h:377-379 | VERIFIED |
| FB0_IOCTL_COPY_CURBUF (FB_WIMO) | 0x6018 | drivers/video/rk29_fb.h:380 | VERIFIED |
| FB0_IOCTL_CLOSE_BUF (FB_WIMO) | 0x6019 | drivers/video/rk29_fb.h:381 | VERIFIED |
| FB1_IOCTL_GET_PANEL_SIZE | 0x5001 | drivers/video/rk29_fb.h:383 | VERIFIED |
| FB1_IOCTL_SET_YUV_ADDR | 0x5002 | drivers/video/rk29_fb.h:384 | VERIFIED |
| FB1_IOCTL_SET_ROTATE | 0x5003 | drivers/video/rk29_fb.h:386 | VERIFIED |
| FB1_IOCTL_SET_I2P_ODD_ADDR | 0x5005 | drivers/video/rk29_fb.h:387 | VERIFIED |
| FB1_IOCTL_SET_I2P_EVEN_ADDR | 0x5006 | drivers/video/rk29_fb.h:388 | VERIFIED |
| FB1_IOCTL_SET_WIN0_TOP | 0x5018 | drivers/video/rk29_fb.h:389 | VERIFIED |
| Handler locations | FB0 ioctls handled in fb0 ioctl switch (e.g. FB0_IOCTL_STOP_TIMER_FLUSH at rk29_fb.c:1945, WIMO cases at 2035-2075); FB1 at rk29_fb.c:2630-2852 | drivers/video/rk29_fb.c:1945-2075, 2630-2852 | VERIFIED |
| Notifier events (used by cpufreq) | RK29FB_EVENT_HDMI_ON 1, HDMI_OFF 2, FB1_ON 3, FB1_OFF 4 | drivers/video/rk29_fb.h:459-462 | VERIFIED |
| Output format codes (OUT_P888/OUT_P666/OUT_P565/etc.) | 0 / 1 / 2 / 4 / 6 / 8 / 12 / 24 / 0x21 / 0x22 | drivers/video/rk29_fb.h:23-32 | VERIFIED |
| Panel resource wiring | mem = RK29_LCDC_PHYS..+SIZE-1, irq = IRQ_LCDC, fb buffer = MEM_FB_BASE (board-defined) | arch/arm/mach-rk29/board-rk29-ddr3sdk.c:409-436 | VERIFIED |

---

## 7. Device tree (.dts) status for RK29

**No .dts or .dtsi files exist for ARM in this tree.** Repo-wide `find -name "*.dts" -o -name "*.dtsi"` returns 138 files, all under non-ARM utility dirs: 135 in arch/powerpc/boot, 1 in arch/x86/platform, 2 in arch/microblaze (platform/boot). Zero under arch/arm.
Source: find over /tmp/clone (census). Confidence: VERIFIED (absence in arch/arm).
Conclusion: this kernel is pre-DT for RK29 — all platform devices are C-registered in arch/arm/mach-rk29/devices.c + board-*.c files.

---

## 8. iomux.h EBC-related mux constants — arch/arm/mach-rk29/include/mach/iomux.h

Count: **28 EBC_* mux-mode constants** (values are mux-mode numbers; 1 = EBC function on that pin):

- GPIO0L (8): GPIO0L_EBC_GDOE (:22), GPIO0L_EBC_SDSHR (:25), GPIO0L_EBC_VCOM (:29), GPIO0L_EBC_BORDER1 (:32), GPIO0L_EBC_BORDER0 (:35), GPIO0L_EBC_SDCE2 (:39), GPIO0L_EBC_SDCE1 (:43), GPIO0L_EBC_SDCE0 (:47)
- GPIO0H (10): GPIO0H_EBC_GDCLK (:71), GPIO0H_EBC_SDOE (:75), GPIO0H_EBC_SDCE5 (:78), GPIO0H_EBC_SDCE4 (:81), GPIO0H_EBC_SDCE3 (:84), GPIO0H_EBC_GDPWR2 (:87), GPIO0H_EBC_GDPWR1 (:90), GPIO0H_EBC_GDPWR0 (:93), GPIO0H_EBC_GDRL (:96), GPIO0H_EBC_GDSP (:99)
- GPIO5H (10): GPIO5H_EBC_SDCLK (:445), GPIO5H_EBC_SDLE (:449), GPIO5H_EBC_SDDO7 (:453), GPIO5H_EBC_SDDO6 (:456), GPIO5H_EBC_SDDO5 (:459), GPIO5H_EBC_SDDO4 (:462), GPIO5H_EBC_SDDO3 (:465), GPIO5H_EBC_SDDO2 (:468), GPIO5H_EBC_SDDO1 (:471), GPIO5H_EBC_SDDO0 (:474)

So the EBC external bus is: 8 chip-enables (SDCE0-5 + BORDER0/1 on GPIO0), 8 data lines (SDDO0-7 on GPIO5C), SDCLK/SDLE (GPIO5D), GDOE/SDOE/GDCLK/GDSP/GDRL/GDPWR0-2/VCOM/SDSHR (GPIO0). Matching iomux-control registers: `RK29_IOMUX_GPIO0L/H_CON` = GRF+0x48/0x4C, `GPIO5H_CON` = GRF+0x74 (iomux.h:480-491). There are also 28 matching `*_NAME` strings for the rk29_mux_api_set() API (iomux.h:494-693). Confidence: VERIFIED (all verbatim).

Also relevant to e-ink panels: GRF pull config regs GRF_GPIO0..6_PULL = GRF base + 0x78..0x90 (iomux.h:695-701).

---

## 9. SRAM (supplementary, not in rk29_iomap.h)

| Item | Value | Source (path:line) | Confidence |
|---|---|---|---|
| SRAM virtual window | 0xFEF00000-0xFEF03FFF (16 KiB): SRAM_CODE_OFFSET 0xFEF00000, SRAM_CODE_END 0xFEF02FFF, SRAM_DATA_OFFSET 0xFEF03000, SRAM_DATA_END 0xFEF03FFF | arch/arm/mach-rk29/include/mach/memory.h:59-64 | VERIFIED |
| SRAM physical base | 0 (per iomap header comment "FEF00000 0 16K SRAM"); no RK29_SRAM_PHYS define exists | arch/arm/mach-rk29/include/mach/rk29_iomap.h:34 | VERIFIED (comment) |

---

## Notes (surprises / gaps found)

1. **EBC/EPD has NO driver in-tree.** `RK29_EBC_PHYS` (0x10114000), `IRQ_EBC` (47), 28 EBC iomux pins, CRU gates `CLK_GATE_HCLK_EBOOK`/`CLK_GATE_DCLK_EBOOK` (cru.h:122-123) and `SOFT_RST_EBC` (cru.h:206) all exist, but grep finds zero code anywhere in drivers/ or mach-rk29 that uses `IRQ_EBC` or `RK29_EBC_PHYS`, and devices.c registers no EBC platform device. The only "ebc" references outside headers are iomux name strings in drivers/char/rk_sysrq.c:142-143 (a debug sysrq table, not a controller driver). For the TB176FL an EBC/EPD driver must be written or ported from a later Rockchip kernel (e.g. rk30xx/rk3188 `drivers/video/rockchip/ebc` — not in this tree).
2. **clock.c is a closed blob** (`clock.uu`); the clock tree is not readable — only clock names ("arm_pll", "ddr", "gpu", "vpu", "nandc", per-cru.h gates) and cpufreq table are in source. Same for ddr.uu, vpu_mem.uu, vpu_service.uu.
3. **Inconsistencies in rk29_iomap.h:** `RK29_EMMC_SIZE` defined twice (:103 and :105 — the second intended as RK29_PIDF_SIZE, so PIDF has no size); `RK29_TIMER2_SIZE` defined twice (:164, :189); `RK29_AXI0_PHYS` (0x1012C000) is the same address as `RK29_GICCPU_PHYS`; no `RK29_EBC_BASE`, `UART2/3_BASE`, `I2S_8CH_BASE`, `SPDIF_BASE`, `RTC_BASE`, `EFUSE_BASE`, `WDT_BASE`, `ADC_BASE`, `SMC_BASE`, `MAC_BASE` virtual defines though other siblings have them.
4. **No HSIC controller** on RK29 per this map — only USBHOST (0x10140000), USBOTG0 (0x10180000), USBOTG1 (0x101C0000). (The task brief mentioned HSIC; the iomap header has no such block.)
5. **Interrupt controller is a GIC** (GICCPU + GICPERI, rk29_iomap.h:77-82) — no VIC. NR_IRQS = 388 (100 AIC + 224 GPIO + 64 board).
6. **NAND driver quirks:** comment/code mismatch on access time (comment says fix to 40 ns, code sets 50, rk29_nand.c:1163-1164); driver is a port of the rk2818 NAND driver (leftover `RK2818_NANDC_BASE` references and "rk2818" log strings); it reserves 5 blocks patched into the mainline header include/linux/mtd/nand.h:52; no vendor read-retry tables of any kind (Hynix 3D/read-retry etc. absent — expected, as RK29 NANDC is plain BCH with driver-level block refresh instead).
7. **FB header bug:** `v_W2_FORMAT(x)` macro is malformed (`(((x)&)1<<9)`, rk29_fb.h:66) — would not compile if used; only `m_W2_FORMAT` mask is used in practice.
8. **cpufreq:** max table point 1200 MHz @ 1.4 V; 816 MHz @ 1.2 V is the mandatory sleep/avg point; display (HDMI+FB1) active triggers an AXI/ACLK limit path. Kconfig `RK29_NEWTON_CLOCK` hints a 1.2 GHz SKU variant existed.
9. **Boot:** zreladdr 0x60408000 = DRAM base 0x60000000 + 0x408000 (params at +0x88000, initrd at +0x800000) — consistent with a 512 MB default (RK29_MEM_SIZE_M=512).
10. **No .dts** — pre-DT; board port must go through devices.c/board-*.c (10 stock boards, none Texet).
