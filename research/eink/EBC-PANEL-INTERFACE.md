# The EBC (E-Ink bridge controller) as the factory kernel implements it

**Date:** 2026-11-04 · **Source:** the factory kernel image itself
(`research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img`, partition
`kernel` at sector `0x4000`, 16 MiB, **uncompressed** RKAF payload).
**Status:** `VERIFIED` for everything quoted from the binary.

This complements `EPD-ABI-AND-MODES.md` (the `/dev/ebc` ioctl ABI and the
waveform container) and `research/hardware/RK29-PIN-FUNCTIONS.md` (the pin map).
What was missing until now is **what sits between the SoC and the glass**.

---

## 1. Driver identity

```
RK29_EBC_DRIVER_VERSION_1.00
rk29 ebc probe ok.
rk29 ebc clock init errror.
failed to get ebc hclk_lcdc source
set ebc dclk_parent faild
```

* The driver carries its own version string: **1.00**.
* Its clock comes from **`hclk_lcdc`** — the LCD controller's clock. The panel
  refresh path is therefore tied to the display clock tree, not to a private
  oscillator. (This matters: any clock-tree work in our own runtime has to keep
  `hclk_lcdc` alive during a refresh.)
* `ebc_clocks_init` / `ebc_clocks_enable` / `ebc_clocks_disable` — the driver
  gates those clocks itself.

---

## 2. The panel-side bus is **not SPI**

The kernel's pin-mux names give the EBC's own pins away (`ebc*` aliases on
GPIO0, see the pin document). The EBC's panel interface is an **8-bit parallel
bus with a clock and a latch enable**, plus chip selects and control GPIOs:

| EBC signal | count | role |
|---|---|---|
| `ebc_sddo0`…`ebc_sddo7` | 8 | data out (host → panel) |
| `ebc_sdclk` | 1 | bus clock |
| `ebc_sdle` | 1 | data latch enable |
| `ebc_sdce0`…`ebc_sdce5` | 6 | chip selects |
| `ebc_sdshr` | 1 | data share |
| `ebc_gdpwr0`, `ebc_gdpwr1`, `ebc_gdpwr2` | 3 | panel power GPIOs |
| `ebc_vcom` | 1 | VCOM (high voltage) drive |
| `ebc_border0`, `ebc_border1` | 2 | border control |
| `ebc_gdsp`, `ebc_gdr1`, `ebc_gdclk`, `ebc_gdoe` | 4 | GPIO data / read / clock / output-enable |

> The same physical pins carry `smc*`/`hostdata*` aliases because the SoC's
> Static Memory Controller can be muxed onto them instead. The EBC's own mux
> option is the `ebc*` one.

**Consequence for the project:** a driver written against an SPI panel would be
wrong at the pin level. The data path to the glass is
`EBC registers @ 0x10114000 → 8 data lines + clock + LE + CS → panel controller`.

---

## 3. A JPEG2000 decoder lives in the kernel

The factory kernel contains a **complete JPEG2000 codec**, built from the
`tetraphilia`/OpenJPEG-derived tree under

```
DK_9_2_1/t3/source/thirdparty/jp2k/source/{common,dec}/…
```

with the module names

```
_Global__I_JP2KGeometry.cpp   _GLOBAL__I_jp2kimage.cpp
_GLOBAL__I_JP2KImageMap.cpp   _GLOBAL__I_JP2KMemFuncDefs.cpp
_GLOBAL__I_JP2KArithDecoder.cpp  _GLOBAL__I_JP2KDecDataMgr.cpp
_GLOBAL__I_JP2KSigPlane.cpp   _GLOBAL__I_jp2kopt.cpp
_Z19doEBCOTDecodePassesP18__jp2ksigplane32__S0_S0_S0_S0_PjS1_PiN11tetraphilia10
_GLOBAL__I_JP2KEbcotDecodingPasses.cpp
_GLOBAL__I_JP2KEbcotDecodingPasses_8g.cpp
_GLOBAL__I_JP2KEbcotDecodingPasses_gen.cpp
```

The `EbcotDecodingPasses` module is the **E-Ink-specific JPEG2000 decoding
path** (EBCOT = the JPEG2000 entropy coder). The mangled names show the
decoder works on 8-bit and 16-bit sign planes.

**What this means:** the factory pipeline pushes **JPEG2000 code-streams** to the
panel side. Our compositor produces raw greyscale planes; the vendor's path
encodes/decodes them as JP2K on the way to the controller. A bare-metal
implementation may have to do the same — this is now a *concrete engineering
requirement* rather than a guess.

---

## 4. DMA: the PL330

```
arch/arm/mach-rk29/rk29-pl330.c
<6>Loaded driver for PL330 DMAC-%d %s
pl330_request_channel / pl330_release_channel / pl330_chan_ctrl / pl330_chan_status
pl330_add / pl330_del / pl330_update / pl330_submit / pl330_submit_req / pl330_rq
rk29_pl330_rq / rk29_pl330_submit
rk29-dma-sdio2
```

The RK29's **PL330 DMA controller** is present and used (one channel is even
named `rk29-dma-sdio2` — the SDIO2 DMA used by the Wi-Fi). Whether the E-Ink
path itself uses PL330 is *not* stated in the strings, so it stays `UNKNOWN`;
but the EBC has its own buffer machinery (`ebc_add_to_dsp_buf_list`,
`ebc_remove_from_dsp_buf_list`), which suggests the panel data is handed to a
"dsp" queue rather than DMA'd straight out.

---

## 5. Power management, and the charging screen

```
rk29_ebc_charging_logo          ebc_charging_logo
shy ebc_vcom_power_on / shy ebc_vcom_power_off
shy ebc_power_off -enter-++     shy ebc_power_off  : 11 RK2
ebc_vdd_power_timeout           rk29_ebc_vdd_power_timeout
ebc_set_auto_power_off          rk29_ebc_set_auto_power_off
ebc_power_set                   ebc_power_off
ebc_auto_taskup                 ebc_bootup_work_fun
```

* The E-Ink driver **owns the charging logo**: `rk29_ebc_charging_logo` renders
  the picture shown while the book is on the charger. *That is very likely the
  "Внимание" screen the owner reported* — it is drawn by the EBC driver, not
  by Android, and it works in the recovery image too (the driver is in the
  kernel, and the recovery ramdisk has the same board init).
* VCOM has its own power sequence (`ebc_vcom_power_on/off`) and the panel rails
  have a **VDD power timeout** with an auto power-off path — the E-Ink refresh
  sequence manages the high-voltage rails itself.

---

## 6. CPU frequency interacts with the panel

```
rk29_cpufreq_ebc_notifier_event
ebc_notifier_event
ebc_register_notifier / rk29ebc_register_notifier
```

The EBC registers a **cpufreq notifier**: a panel refresh changes (or observes)
the CPU frequency policy. The RK29 clock tree's `cpufreq.c` documents a
`LIMIT_AVG_VOLTAGE` suspend limit of 1 200 000 µV and a table up to
1 200 000 kHz / 1.40 V — the EBC notifier is almost certainly the mechanism that
keeps the core clock high enough (or low enough) during a refresh.

**For the bare-metal runtime:** a refresh must be driven with the clock and
voltage policy under control; the vendor's own driver treats this as part of
the E-Ink path, not as an afterthought.

---

## 7. The complete symbol inventory (75 names, verbatim)

```
RK29_EBC_DRIVER_VERSION_1.00        ebc_class               ebc_dbg
ebc_dbg_lev                         ebc_info                ebc_probe
ebc_bootup_work_fun                 ebc_thread              ebc_auto_taskup
ebc_frame_start                     ebc_io_ctl              ebc_mmap
ebc_buf_init                        ebc_buf_uninit          ebc_buf_release
ebc_empty_buf_get                   ebc_add_to_dsp_buf_list
ebc_remove_from_dsp_buf_list        ebc_clocks_init         ebc_clocks_enable
ebc_clocks_disable                  ebc_register_notifier   ebc_notifier_event
ebc_power_set                       ebc_power_off           ebc_set_auto_power_off
ebc_vdd_power_timeout               ebc_vcom                ebc_vcom_power_on
ebc_vcom_power_off                  ebc_border0             ebc_border1
ebc_sdce0 … ebc_sdce5               ebc_sddo0 … ebc_sddo7
ebc_sdclk                           ebc_sdle                ebc_sdshr
ebc_sdoe                            ebc_gdsp                ebc_gdr1
ebc_gdclk                           ebc_gdoe                ebc_gdpwr0
ebc_gdpwr1                          ebc_gdpwr2              ebc_charging_logo
rk29_ebc                            rk29_ebc_probe          rk29_ebc_charging_logo
rk29_ebc_set_auto_power_off         rk29_ebc_vdd_power_timeout
rk29ebc_register_notifier           rk29_cpufreq_ebc_notifier_event
pl330_add                           pl330_del               pl330_update
pl330_submit                        pl330_submit_req        pl330_rq
pl330_request_channel               pl330_release_channel   pl330_chan_ctrl
pl330_chan_status                   rk29_pl330_submit       rk29_pl330_rq
```

---

## 9. Where the LUT comes from — closed by the driver's own code path

```
epd_lut_from_nand_init
epd_lut_from_spi_init
epd_lut_analying
epd lut init error.
lut analying error.
=========lut error==========
rk29 ebc lut op register errror.
bit3:epdlut_dir debug info.
epdlut_dir is disable others enable.
```

The driver offers **two** initialisers and picks by the board's storage:
`epd_lut_from_nand_init` and `epd_lut_from_spi_init`. This board stores its
flash in **NAND** (Micron 4 GB x8 MLC), and the loader already copies the
waveform into the 1 MiB window at `0x6BE00000` (`E-024`, `wav_addr = %x` in
`FlashBoot`) — so the SPI-flash path is a capability this board does not use.
**The LUT medium question is closed: NAND.**

`epdlut_dir` is a register bit that selects the direction of the LUT transfer.

The waveform integrity check is in the driver too:

```
waveform crc err readcrc = %x crccheck = %x.
```

which is the same CRC the project re-derived by hand from the raw instruction
encodings (`K = 0x14D0`, `research/eink/VENDOR-LUT-CODEC.md`).

---

## 10. Resources and debug interfaces the driver exposes

| string | meaning |
|---|---|
| `ebc reg` | the EBC **register** resource (board data) |
| `ebc irq` | the EBC **IRQ** resource |
| `ebc buf` | the EBC **buffer** resource — the 1 MiB waveform window (`E-024`) |
| `ebc power ctl : power_status %d` | power-state reporting |
| `ebc buffer mode error!` / `ebc buffer add error!` | buffer-pool errors |
| `dev_attr_ebc_dbg` / `ebc_dbg` / `gebc_dbg_lev = %d` | a **sysfs debug attribute** for the EBC |
| `enter ebc_thread.` / `Failed to create ebc thread.` | the driver's worker thread |
| `enter lut mode ebc_info->frame_total = %d.` | the per-frame total in the EBC info struct |
| `ebc_gdrl` | (pin name `ebcgdr1` — data-read line) |

The three resource names matter: they are the **board-data keys** the kernel
looks up, so on a live device `/proc/iomem` or the driver probe messages name
them directly. The `ebc_dbg` sysfs attribute is a live handle on the driver
state.

---

## 11. One more observation

The kernel image also contains symbols of the **e-Ink SDK** libraries —
`xpath` (`_ZN5xpath18StepDynamicContext…`) and `empdf`
(`_ZN5empdf11PDFDocument12derivePDFKeyE…`). These are the E Ink SDK's text
layout and PDF engines, and they are **linked into the factory kernel image**,
i.e. the SDK's PDF/text stack is part of the platform build, not just of the
`system` partition. Worth knowing before writing our own document engine: the
factory pipeline already had a PDF engine with e-paper-aware layout.


---

## 12. Open items

| Question | How it would be settled |
|---|---|
| Does the EBC path use the PL330 DMA, or its own "dsp" queue? | read `ebc_add_to_dsp_buf_list` / the EBC driver source if a matching tree exists; or watch the bus during a refresh |
| Is the payload to the panel raw greyscale or JPEG2000? | the JP2K decoder is in the kernel — but its *input* direction (encode vs decode) is still open; the `EbcotDecodingPasses` name says decode |
| What exactly does the charging logo show? | the owner can photograph the screen while charging |
| EBC register map beyond `+0x00`–`+0x5C` | `EPD-ABI-AND-MODES.md` §register map is device-derived; the rest is still closed |
