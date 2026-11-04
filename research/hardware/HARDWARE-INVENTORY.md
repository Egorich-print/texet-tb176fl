# Hard-wired / inferred inventory — teXet TB-176FL

| Item | Value | Evidence | Confidence | Source |
|---|---|---|---|---|
| SoC | **Rockchip RK2906** (rk29 SoC family; kernel arch `mach-rk29`) | chip top mark `Rockchip RK2906 APSB284 1347`; cross-checked by the factory kernel's Vivante Galcore GPU (RK2906's GC800, not RK2918's Mali-400) | VERIFIED | teardown photo `photo1-soc-nand.jpg`; image offset 0x4499f1 (`E-002b`) |
| CPU | ARMv7 (Cortex-A8), procfs exporter strings | kernel string `CPU implementer`, `CPU part`, `CPU architecture` | CORROBORATED | kernel image 0x4bdd92 |
| DRAM base | 0x60000000 | RKAF `BEGIN RAM base_addr` | VERIFIED | offset 0x2b6c0 |
| DRAM size | **256 MiB** (WINS `VP5TQ2G1635FFP-F9`, 2 Gbit DDR3, 128M×16, 96-ball) | chip top mark; √-validated for RK290x in Rockchip's DDR support list | VERIFIED | teardown photo; the RKAF `size=128` is the SDK template's value (`E-029b`, `E-092`) |
| RAM base | 0x60000000 | `base_addr=0x60000000`, `atag_addr=0x60000800`, `krnl_addr=0x60008000` | VERIFIED | offset 0x2b6c0 |
| NAND flash | NAND, mtd_id=rk28xxnand | flash param + mtdparts cmdline | VERIFIED | offset 0x2b600, 0x577d0 |
| Wi-Fi | **Realtek RTL8188EUS** (802.11n 1×1, USB 2.0) | chip top mark `RTL8188EUS`; driver strings `8188eu`, `rtl8188e_iol_efuse_patch` | VERIFIED | teardown photo; image 0x441d4f |
| Touch | Cypress TrueTouch CYTTSP (`cytts_touch`) | `cytts_touch_ts_resume`, `cyttsp_touch_i2c_hw_reset` | VERIFIED | image 0x4484f3 |
| PMIC/E-ink power | TI TPS65185 ("papyrus") | `pmic-tps65185-i2c.c`, papyrus I2C | VERIFIED | image 0x4da6b9 |
| E-ink controller | RK29 EPD/EBC + LUT | `rk29fb_probe`, `epd_lut_from_nand_init`, `rk29_ebc_set_auto_power_off` | VERIFIED | image 0x43e270 |
| Frontlight | RK28 backlight (`rk28_bl`) | `/sys/class/backlight/rk28_bl/brightness` | VERIFIED | image 0x41042e5 |
| Battery | voltage + NTC temp | `ntc temperature = %d` in EPD power | INFERRED | image 0x4d9448 |
| USB | DWC OTG (`dwc_otg`) | `dwc_otg.*` strings | VERIFIED | image 0x447a05 |
| VPU | YES — RK VPU service | `VPU_SERVICE: Compatible HW found`, `vpu_mem` | CORROBORATED | image 0x4c27b6 |
| GPIO banks | 7 RK29 GPIO IRQ banks | `rk29_gpio_irq_setup: %d gpio irqs in 7 banks` | VERIFIED | image 0x4c18ad |
| GPU/3D | Vivante Galcore | `galcore.baseAddress` | VERIFIED | image 0x4499f1 |
| Kernel build | songhongyang@..., Jan 23 2014, gcc 4.4.0, 2.6.32.27 #1870 PREEMPT | version string | VERIFIED | image 0x408b90 |
| Flash layout | partitions | mtdparts | VERIFIED | offsets 0x2b600, 0x577d0 |
"