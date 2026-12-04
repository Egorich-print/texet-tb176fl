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

The current release blocker is the **frame**: the panel has not driven one yet.
The bus is no longer the question. It is **high** at boot and before the first
TPS65185 transaction (`E-392`), and what used to take SCL down was our own
**combined** register read — one address phase, the write phase, then a
repeated START and the read phase. That leaves the controller driving SCL low,
and nothing the driver can write releases it afterwards — not the reset, not
the clock gate, not `CTRL`/`ENABLE`, not either pull, and not a full controller
bring-up before the mux returns (`E-388`…`E-391`). The same clear *does* work
on a bus no phase has touched (`E-392`, I²C2: cleared, then the touch
answered).

The pointer write and the read, sent as **two** transactions, both complete at
the first ladder rate and the line stays high (`E-398`), so the driver reads
registers that way now: `Tps65185::read_reg` sends the pointer, then the read,
and `identify()` keeps its `ENABLE = 0` and its ready flag. On Board39 that
carried the whole rail — `chip id=0x65`, `ENABLE 0x20 → 0xAF`, the VCOM
read-back echoing `0xAD`, and the part holding code 173 (1730 mV) **before**
the kernel wrote anything (`E-399`). The factory's combined transfer is kept
whole as `read_reg_factory` for the day this controller's repeated START is
fixed, and a host test still pins it as one transaction.

What is left is the panel's own path: with the rail up, a frame has to reach
the glass. The `scan` variant stages none (`frame=NO-DONE`, `img=BAD`), so the
next image is `BOARD_VARIANT=panel`. Host and QEMU checks cannot establish
panel release readiness. Do not force SCL high, change pulls experimentally or
use a synthetic waveform on the real panel.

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
