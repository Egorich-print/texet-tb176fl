# SoC register map (RK2918 family)

Peripheral base addresses must be taken from Rockchip RK29xx datasheet / mainline `arch/arm/mach-rockchip` / U-Boot `board/rockchip`. The factory image does not embed a full register map.

Known peripheral groupings (from kernel strings):
- `rk29_i2c.0`, `rk29_i2c.1` — I2C controllers (VERIFIED presence; bases UNKNOWN from image)
- GPIO: 7 banks, `rk29_gpio_irq_setup` (VERIFIED presence)
- EBC/EPD controller: `rk29_ebc`, `rk29fb` — E-ink display engine (VERIFIED presence)
- VPU: RK VPU service compatible HW (CORROBORATED presence)
- Galcore GPU: base address runtime-param `galcore.baseAddress` (INFERRED configurable)
- DWC OTG USB (CORROBORATED)
- Backlight: `rk28_bl` @ `/sys/class/backlight/rk28_bl` (VERIFIED)

All numeric base addresses for I2C/GPIO/SPI/UART/ADC/PMC: UNKNOWN from this image; consult RK2918 TRM. (Task outcome: need physical device / datasheet for exact bases.)
PY