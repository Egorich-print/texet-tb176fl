# Power tree — teXet TB-176FL

- PMIC: TI TPS65185 ("papyrus") for E-ink panel rails (VERIFIED: `pmic-tps65185-i2c.c`)
- E-ink panel power sequencing via `rk29_ebc_set_auto_power_off` (VERIFIED)
- Frontlight: `/sys/class/backlight/rk28_bl` (VERIFIED)
- Battery reporting: NTC temperature in EPD path (`ntc temperature`) (INFERRED)
- Charger/regulator topology, rails (core, IO, DDR, panel HV, VCOM) — UNKNOWN without datasheet/hardware.
PY