# teXet TB-176FL — v92 Home | 18 December 2026

**v92 changed the address pair read back from the E-Ink controller (EBC). Home remained unreadable, and both runs failed the panel shutdown check. Neither image is a release candidate.**

## What the two runs showed

| Run | Reset readback after ACK (`+0x24` / `+0x28`) | Home after address writes, before LUT staging | Home after ACK and DONE clear | Home IRQ wait |
|---|---|---|---|---:|
| #93 · v91p | `6139CA00 / 6135B000` | `6139CA00 / 6135B000` | `6139CA00 / 6135B000` | 636.280 ms |
| #94 · v92 | `6135B000 / 6135B000` | `6135B000 / 6135B000` | `6135B000 / 6139CA00` | 636.995 ms |

v92 uses one white source for both reset inputs, then keeps it as history and puts Home in the next slot (`+0x41A00`). The checkpoints bracket the readback change; they do not locate the latch event or identify what DMA fetched. The probe reads `+0x00…+0x3C`, not the LUT window or `+0x50`. Both runs completed reset (64/64/29 phases) and Home (54 phases, IRQ `0x6C2A`), with reset/Home current-buffer CRCs `43649559` / `7B0EC708`. The 64-phase pages read `0x002A` at DONE and `0x0028` after ACK despite a `0x8028` control write; a six-bit count field is an interpretation, not a specification. Evidence: [research/eink/PANEL-RUNS-2026-12-17.tsv:94–95](../../research/eink/PANEL-RUNS-2026-12-17.tsv#L94-L95), [reports/v92-audit/v91p.txt:3–15](../../reports/v92-audit/v91p.txt#L3-L15), [reports/v92-audit/v92.txt:3–15](../../reports/v92-audit/v92.txt#L3-L15), [firmware/drivers/src/lib.rs:644–689](../../firmware/drivers/src/lib.rs#L644-L689), [firmware/kernel/src/display.rs:846–875](../../firmware/kernel/src/display.rs#L846-L875) · [1189–1207](../../firmware/kernel/src/display.rs#L1189-L1207).

**Optical result: negative in both runs.** Cue-matched captures showed none of the three required labels legibly. Band variation fell (σ 4.658 → 3.818), but one capture per version does not establish a causal improvement. The address change therefore did not restore Home in this test. The earlier v91 run also remained unreadable after removing two pre-LUT `+0x50` writes, so those writes were not necessary for the defect to appear. Evidence: [research/eink/PANEL-NOISE-2026-12-17.md:637–649](../../research/eink/PANEL-NOISE-2026-12-17.md#L637-L649), [reports/v92-audit/map.html:1](../../reports/v92-audit/map.html#L1). [Optical acceptance criterion](../home-2026-12-12/REPORT.md#L43).

## Where the OEM comparison stops

The archived Unicorn oracle executes selected OEM ARM routines with synthetic descriptors and a successful waveform callback. It shows a shared descriptor for the first reset, history carried into the next submit, and 874 modeled Home MMIO writes, including 864 LUT words. It is not a Linux/Android boot, a stock board trace, or an exact sequence match: the modeled OEM prefix still has the two `+0x50` writes absent from v91 and its successors. The OEM addresses are model inputs. Register readback and wait times do not establish actual LUT/DDR fetches, FIFO behavior, panel signals, or the final stock ACLK. Three `AD/00/FA` checks per run (before panel power-up, first reset GO and Home GO) confirm held VCOM code/power-good, not voltage. Neither the last OEM VCOM write nor panel temperature was measured. Evidence: [reports/v92-audit/oracle.txt:1–13](../../reports/v92-audit/oracle.txt#L1-L13), [reports/v92-audit/map.html:1](../../reports/v92-audit/map.html#L1), [research/eink/PANEL-NOISE-2026-12-17.md:627–631](../../research/eink/PANEL-NOISE-2026-12-17.md#L627-L631) · [647–649](../../research/eink/PANEL-NOISE-2026-12-17.md#L647-L649). [Producer layout and DSP limits](../../research/eink/DSP-CONSUMES-WHAT.md#L94-L115).

## Shutdown and boot identity

Both runs read `CLKGATE3 = 0x000003C7` at teardown instead of `0x002003C7`: bit 21 (`hclk_cpu_display`) did not read back as gated. The check failed after frame completion; it neither proves the rails stayed on nor explains the unreadable frame. Evidence: [research/eink/PANEL-NOISE-2026-12-17.md:649](../../research/eink/PANEL-NOISE-2026-12-17.md#L649), [firmware/kernel/src/panel_control.rs:116–163](../../firmware/kernel/src/panel_control.rs#L116-L163). [Clock-mask definition](../../crates/platform-rk29/src/bringup.rs#L258-L283) · [Teardown writes](../../crates/platform-rk29/src/bringup.rs#L717-L745).

| Run | Prepared boot image SHA-256 (2,588,672 bytes) | Full post-write `boot` readback SHA-256 (16 MiB) |
|---|---|---|
| #93 · v91p | `264c05830143b41423eb7565ac95c7444117defcac23808dbd50624391ab35be` | `3d37ecc1d291995c2fc3a1e0a463ff505d68c8ef7bff095575f7a86ecd135e2f` |
| #94 · v92 | `aa34c855d82ff6b7b1dda9a09eb22d72f3a78a5348fa1895e03cbe58fea0c716` | `484f14d8c02a6db32408700c4f8c641fc3e2cb017ba4148bae51d679eb893fdb` |

All four hashes were recomputed from local files. The archive records 632 image pages and all eight applicable loader rules passing for each write. Evidence: [reports/v92-audit/v91p.txt:1](../../reports/v92-audit/v91p.txt#L1), [reports/v92-audit/v92.txt:1](../../reports/v92-audit/v92.txt#L1), [research/eink/PANEL-NOISE-2026-12-17.md:645](../../research/eink/PANEL-NOISE-2026-12-17.md#L645).

## Next options

| Option | Cost and risk |
|---|---|
| **First, offline:** check bit-21 ownership, teardown ordering and error propagation against existing evidence; prepare a regression check. | No flash or powered run. Low risk; a host check cannot prove the gate closes on silicon. Do not mask the failed readback. |
| **After teardown clearance:** one held-VCOM diagnostic with a known asymmetric pattern and distinct predicted edges for competing fetch layouts. | One independently verified image/write and one cue-matched capture; flash and panel-drive risk. A uniform result may still be ambiguous. A diagnostic does not count as Home. |
| **If the diagnostic is inconclusive:** compare stock and custom clocks, panel signals and VCOM under matched conditions. | Requires bench access, instrumentation and a safe stock baseline. Probe loading, rail and recovery risks; do not guess at ACLK/DDR settings or sweep VCOM blindly. |

No flash or reboot is recommended while teardown is unresolved. The default firmware path is [not safe as a control](../home-2026-12-12/REPORT.md#L27-L33): it requests PMIC EEPROM programming. Raw captures, private boot images and vendor inputs remain local. The linked summaries and analysis scripts are available for inspection.
