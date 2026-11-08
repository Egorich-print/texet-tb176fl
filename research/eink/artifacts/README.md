# Third-party artefacts — reference data, not source

This directory holds **reference artefacts** that the mission measured but does
**not** redistribute. Nothing here is linked into the firmware, and nothing here
is covered by the project's `Apache-2.0 OR MIT` licence.

## `waveform-rk2906-oem.rkf` (not committed)

| | |
|---|---|
| What | Rockchip's RK2906 **OEM data packet** waveform — an E-Ink LUT container of the kind the bootloader copies to DRAM at `0x6be00000`. **⚠️ It is not this board's waveform (`E-204`):** the container declares the panel **`ED060XC5`**, a **1024×758** "Pearl" panel on the V220 FPL platform, while this board's panel is **800×600** (the V220E 800×600 "Pearl" family). Everything measured from it therefore describes a *different* panel |
| Size | 70 452 bytes (`0x11334`) |
| SHA-256 | `310a80a4c57766d812757ecb16f590e47779321b71e2ab66f8e38bdc8dafa877` |
| Source | `https://github.com/jerry2012/rk2906_tools` → `OemDataPacket/waveform.rkf` (fetched 2026-11-04) |
| Licence | **unknown** — the upstream repository ships no licence file, which is why the file is *not* committed here |

Re-fetch it with:

```bash
curl -sSL -o research/eink/artifacts/waveform-rk2906-oem.rkf \
  https://raw.githubusercontent.com/jerry2012/rk2906_tools/master/OemDataPacket/waveform.rkf
shasum -a 256 research/eink/artifacts/waveform-rk2906-oem.rkf
# 310a80a4c57766d812757ecb16f590e47779321b71e2ab66f8e38bdc8dafa877
```

The file is git-ignored; `crates/platform-rk29`'s real-blob test **skips itself**
when the artefact is absent, and runs when it is present.

## What was measured from it (2026-11-04)

* It **passes the kernel's own validation** — `tools/kernel-recover/validate_lut_blob.py`:
  size field `0x11330` (≤ the kernel's `0x40000` limit), `rkf:v` at `+8`,
  `Einks` at `+0x1C`, and the trailing CRC-32 (`0xC907F383`) computed with the
  kernel's own algorithm — measured bit-exactly against the emulated
  `crc_32` (`tools/kernel-recover/verify_crc_emulation.py`).
* **All 70 records decode** with the recovered codec
  (`tools/kernel-recover/decode_waveform.py`): 5 mode paths × 14 temperature
  bands, boundaries 3, 6, 9, …, 43 °C.
* The de-obfuscated weight table at `+0x6D0` sums to 138 096 — the frequency
  count of the encoded corpus, exactly what the encoder would have written.
* Panel code at `+0x2C`: `V220_C105_60_WN5E21_ED060XC5_CTC`.

What it does **not** prove: that this is *this board's* file. It is the RK2906
reference packet's waveform; the device's own NAND copy is still to be read
(`scripts/rkflashtool-nand-hunt.py`, read-only, in Rockchip LOADER mode).
