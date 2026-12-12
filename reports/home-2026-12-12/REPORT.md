# teXet TB-176FL — first readable Home | 12 December 2026

**Board92: unreadable. New firmware: not observed on glass. Hardware: STOP.**
The panel clears and responds to tone. No photograph yet shows the intended page.
A successful boot, frame interrupt or buffer CRC cannot establish legibility.

## What reached the glass

| Experiment | Observation | Limit |
|---|---|---|
| Board83, 10 Dec; Board84 check, 11 Dec | Home and diagnostic payload CRCs matched the host (`0x259A2CFF`, `0x85240654`). A lit rerun of the **same image**, not a new write, went from 169.5 after panel reset to 103.3 after the diagnostic frame. | Ink moved; the four quadrants did not appear. Only the first sweep point ran. [BOARD83-STATUS.md:9–39](../../docs/BOARD83-STATUS.md#L9-L39) |
| Board85–89, 11 Dec | Paper/ink means were 140.7/99.9. Board86 Home averaged 132.6. Board87 could not drive a second experiment. Board88 row-wise Home showed a band; Board89 still lacked quadrants. | Neither packing reproduced spatial structure. Mean brightness does not identify a pixel map. [BOARD83-STATUS.md:175–218](../../docs/BOARD83-STATUS.md#L175-L218) |
| Board90–92, 11 Dec | Home at code 167 averaged 126.5 vs 132.6 at 173. Four passes at 173 darkened Home to 120.6; twelve still gave no readable labels. | Two setpoints, not a completed sweep or measured rail voltages. Repeating one payload is not a second reset → Home. [BOARD83-STATUS.md:221–229](../../docs/BOARD83-STATUS.md#L221-L229) · [prepared-images.json:5324–5395](../../research/device/prepared-images.json#L5324-L5395) |

## Last verified boot state — 11 December, not 12 December

The registry identifies the [Board92 image:5376–5407](../../research/device/prepared-images.json#L5376-L5407), not proof of installation. The local verification and capture records show:

- **Morning:** the 2,703,360-byte range passed verification before the SoC reset (`RESETDEVICE` returned 0). Empty pages mixed erased and zero bytes, so the raw range hash differs from the image hash. At 05:09 MSK the camera captured the mode-5 **panel** reset and Home separately; their cues were 89.007 s and 116.722 s. `BOOT_OK` followed at 128.894 s.
- **Later, read-only:** one full 16 MiB snapshot confirmed Board92, 660 pages, loader digest and all eight applicable rules. Every byte after the image matched the pre-write backup, including the gap to 4 MiB. No independent second read or subsequent reset is established by that audit. This is a snapshot, not a claim about the live device.

| SHA-256 | Value |
|---|---|
| Board92 image | `98614b67d76d879325ba838825ce28ab9686eaa086a15458583881815adca1bd` |
| Full boot snapshot | `22389907190d181ea284ed62c49d24c1600c1f30410094490de929d13d6ad7bf` |

## What changed offline

**Repeatability.** The original sweep consumed its HAL; rebuilding it exposed a second problem: fresh buffers on a 16 MiB bump heap. Board92 used 14,780,627 bytes. The [board path:745–778](../../firmware/kernel/src/panel_hw.rs#L745-L778) now retains one `PanelRun`. [display.rs:2913–2993](../../firmware/kernel/src/display.rs#L2913-L2993) checks two complete experiments: stable, aligned, disjoint DMA buffers, white reset pairs and identical Home CRCs. The host allocation model left 1,198,125 bytes after a 256 KiB reserve. Neither real heap headroom nor a second physical frame is proven.

**EEPROM STOP.** Even a fixed-code [ordinary boot:2621](../../firmware/kernel/src/vcom_hw.rs#L2621) sets [VCOM2 bit 6](../../crates/platform-rk29/src/vcom.rs#L998-L1004). The [TPS65185x datasheet, §§8.3.7.2, 8.6.5](https://www.ti.com/lit/ds/symlink/tps65185.pdf) identifies `PROG` as EEPROM programming and `INT_STATUS1[0]` as completion (`PRGC`), not rail readiness. **Do not reboot Board92 as a control or run a sweep.**

The opt-in [held path:2375–2452](../../firmware/kernel/src/vcom_hw.rs#L2375-L2452) avoids VCOM writes, checks all nine code bits against 173 and masked power-good against `0xFA` before panel power-up and again before reset and Home GO. Failure blocks further drive and triggers shutdown attempts. It allows [one experiment only:103–120](../../firmware/kernel/src/panel_hw.rs#L103-L120). The 12 Dec host run recorded 183 passes including [held tests:1687–1730](../../firmware/kernel/tests/vcom_hw.rs#L1687-L1730); that is not a full release gate or hardware clearance.

**Stage 2 — DSP fetch still unknown.** The [OEM trace:18–37](../../research/eink/DSP-CONSUMES-WHAT.md#L18-L37) and [packer:275–322](../../crates/platform-rk29/src/ebc.rs#L275-L322) constrain the producer. Of 32 offline layouts, one met all producer checks: `(599−x) × 448 + floor(y/2)`, even `y` low nibble. Swapping both register-half roles and traversal axes can yield identical addresses. Matching archived Home and diagnostics does not tell us how the DSP combines history/current (`0x24/0x28`) or whether it clocks the 48-byte row remainder. [EMULATOR-PLAN.md:104–144](../../docs/EMULATOR-PLAN.md#L104-L144)

## Next decision

1. **First: offline review and full gate.** Zero writes; verify the no-programming path, fault cleanup and capture timing. Host tests cannot measure the panel.
2. **Only after clearance:** one independently verified held-code, single-pass Home image. Cost: one boot write and powered observation; risk: flash or rail failure. Stop on any verification, power or capture gap. Two experiments require separate validation beyond the current held limit.
3. **If still unreadable:** budget one additional diagnostic image only for distinct predictions. At portrait `y=400` the asymmetric white-pad specimen predicts edges at `x=74/170/304/425/570` under OEM-current decoding and none under linear 300-byte reads. A uniform result cannot distinguish white history from lost spatial response. Do not iterate strides or increase passes.

**Acceptance:** compare a lit, cue-matched photograph of the actual Home with the same build’s host reference. **ЧАСЫ**, **НЕДАВНИЕ** and **БИБЛИОТЕКА** must be readable in their expected positions. A usable Home photo without them is **unreadable**; a missing or unusable photo is **unknown**. A diagnostic pattern never counts as Home.
