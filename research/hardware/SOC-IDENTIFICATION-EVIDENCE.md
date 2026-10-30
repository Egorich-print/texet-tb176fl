# SoC identification evidence — teXet TB-176FL

## Strongest discriminator
Factory firmware flash-parameter block at image offset 0x57600 declares:
```
FIRMWARE_VER:1.0.1
MACHINE_MODEL:rk29sdk
MACHINE_ID:007
MANUFACTURER:RK29SDK
MAGIC: 0x5041524B
MACHINE: 2929
CHECK_MASK: 0x80
KERNEL_IMG: 0x60408000
CMDLINE: console=ttyS1,115200n8n ... mtdparts=rk29xxnand:...
```
Combined with kernel architecture `mach-rk29`, path strings `arch/arm/mach-rk29/`, and drivers prefixed `rk29_` (gpio, cpufreq, ebc, fb). Conclusion: Rockchip RK2918 (rk29 SoC).

## Corroborating (kernel symbols found)
- `rk29_gpio_irq_setup: %d gpio irqs in 7 banks` @ 0x4c18ad
- `rk29_cpufreq_*` @ 0x4091f7
- `rk29fb_probe`, `rk29_ebc_*` @ 0x43e270/0x43e361
- `mach-rk29/vpu_mem.c`, `arch/arm/mach-rk29/cpufreq.c` @ 0x4c211e/0x4c2448
- `rk29_send_power_key` @ 0x44849e

## Secondary parameter block (older)
Offset 0x2b600 declares `machine_model=rk2818sdk`, `mtd_id=rk28xxnand`, RAM 128MB @ 0x60000000. This is an artifact of the rk28xx NAND driver naming; the actual kernel platform is rk29 (MACHINE: 2929). Treat as corroborated, not contradictory.

## Kernel
`Linux version 2.6.32.27 (songhongyang@xrz123-OptiPlex-780) (gcc version 4.4.0 (GCC) ) #1870 PREEMPT Thu Jan 23 10:16:11 CST 2014` @ image 0x408b90 (also 0x9c8b90).

## RKFW header
Magic `RKFWf` @ 0x0; BOOT loader section @ 0x60 `BOOTf`, USB loader ID `RK29XX_DDR_USB_V2.0` (UTF-16) @ 0xd0, plug name `rk29usbplug` @ 0x100. This matches Rockchip RK29 family USB loader (MASKROM/LOADER).
PY