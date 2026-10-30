# Hardware unknowns requiring physical device
- Exact pinmux (GPIO, I2C, SPI, EPD, touch, frontlight PWM, buttons)
- Peripheral base addresses numeric (RK29 TRM)
- Battery capacity, charger IC, charger current
- Frontlight LED arrangement (series/parallel, PWM freq)
- Touch controller bus address, CYTTSP firmware revision
- Wi-Fi antenna layout; RTL8188EUS is USB-attached (likely)
- Does RK2918 VPU actually decode video on this kernel build? Strings show compatible HW found — but runtime decode capability unverified; RK2918 VPU is video decoder present (contrary to assumption "no VPU"). Confidence CORROBORATED.
- NAND vs eMMC; NAND size; wear
- EPD controller: direct-drive by SoC EBC (strings indicate rk29_ebc + rk29fb), not separate MCU — CORROBORATED.

Confidence tags used: VERIFIED / CORROBORATED / INFERRED / UNKNOWN.
PY