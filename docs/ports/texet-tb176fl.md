# teXet TB-176FL reference port

* **Status:** `HARDWARE_BOOT`; **not** `PANEL_VERIFIED`
* **SoC:** Rockchip RK2906, ARMv7-A (`VERIFIED` from the chip top mark)
* **Panel:** 600 × 800 greyscale E-Ink
* **Primary evidence:** [`../../research/EVIDENCE-INDEX.md`](../../research/EVIDENCE-INDEX.md)
* **Current state:** [`../MISSION-STATE.md`](../MISSION-STATE.md)
* **Recovery:** [`../flashing/RECOVERY-PLAN.md`](../flashing/RECOVERY-PLAN.md)

This is the port against which the reusable reader core is developed. The
bare-metal kernel has executed on the physical board and reaches its ordered
boot milestones; host tests and the QEMU model exercise the document, UI,
compositor, scheduler and panel-driver paths.

The current release blocker is the panel power/control path. The bus is
**high** at boot and before the first TPS65185 transaction (`E-392`), and it
is our own first address phase that leaves SCL low: the controller reports
*busy* with **no** NACK, i.e. the clock never rose (the driver now names the two
cases apart — `bus-busy` when no phase was ever started, `timeout` when a phase
never ended), and once that has
happened nothing the driver can write releases the line — not the reset, not
the clock gate, not `CTRL`/`ENABLE`, not either pull, and not a full
controller bring-up before the mux returns (`E-388`…`E-391`). The same clear
*does* work on a bus no phase has touched (`E-392`, I²C2: cleared, then the
touch answered), so the remaining question is what the first phase on I²C1
meets — the rail's own power state, since the speed ladder runs **before**
the rail is powered. Host and QEMU checks therefore cannot establish panel
release readiness. Do not force SCL high, change pulls experimentally or use
a synthetic waveform on the real panel.

## Port layers

| Layer | Implementation |
|---|---|
| SoC support | `crates/platform-rk29` |
| Panel driver | `firmware/drivers` |
| ARMv7-A boot and board integration | `firmware/kernel` |
| Board image construction | `scripts/build-board-image.sh` |
| Host simulation | `crates/eink-simulator`, `apps/simulator-cli`, `scripts/sim-play.py` |
| Engineering console | `apps/desktop-companion` |

The board-image script is mandatory for physical-board artifacts. The default
kernel configuration links the QEMU model at a different origin; reusing that
ELF on the board is invalid even when it is a well-formed executable.

## Before changing this port

Read `PORTING.md`, the current mission state and the evidence index. Preserve
factory recovery, use the repository's image preflight/backup/read-back gates,
and keep host, emulator and hardware evidence separate. Existing device-specific
authorisations are operational records for this project, not a template that
permits arbitrary writes to other devices.
