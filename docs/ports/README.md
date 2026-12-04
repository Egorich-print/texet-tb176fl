# Hardware ports

Start with [`../../PORTING.md`](../../PORTING.md). Each port needs a document
based on [`PORT-TEMPLATE.md`](PORT-TEMPLATE.md), reproducible evidence and an
honest maturity level.

| Device | SoC / architecture | Maturity | Port document | Current boundary |
|---|---|---|---|---|
| teXet TB-176FL | Rockchip RK2906 / ARMv7-A | `HARDWARE_BOOT` | [`texet-tb176fl.md`](texet-tb176fl.md) | Kernel and I²C diagnostics have run on the physical board; panel release is blocked by the first address phase on I²C1 leaving SCL low (busy, no NACK) — the bus is high before it, and no register the driver can write releases it (`E-392`). Host/QEMU success is not panel verification. |

Do not add a device as `PANEL_VERIFIED` until its real waveform, VCOM/power
sequence, refresh output and recovery have all been verified. A planned port
may be listed as `PROPOSED` with an issue link, but no hardware claim should be
made before evidence exists.
