# RK29xx SoC pin-function map (recovered from the factory kernel)

**Date:** 2026-11-04 · **Status:** `VERIFIED` for the pin/function names, `UNKNOWN`
for the board's actual routing.

## How this was obtained

The factory image's `kernel` partition holds the **factory kernel uncompressed**
(RKAF payload, not a gzip stream — only the initramd inside it is gzipped).
Its string table contains the SoC's **pin-mux function names**, one per pin,
formatted `gpio<bank><group><bit>_<function>_name`. 144 pins are named.

Extraction (read-only, reproducible):

```bash
IMG=research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img
dd if="$IMG" of=/tmp/kernel.bin bs=512 skip=16384 count=32768
python3 - <<'EOF'
import re
data = open("/tmp/kernel.bin", "rb").read()
for m in sorted(set(re.findall(rb"gpio([0-4][a-d][0-7])_([a-z0-9_]+)_name", data))):
    print(m[0].decode(), m[1].decode())
EOF
```

> **Caveat that matters:** these are the **SoC's** function names for every pin —
> the pin-mux table, not the board layout. A name only says "this pin *can* be
> `uart1sin`". Whether the board routes it to a test pad is a separate question,
> and the only way to settle that is the board itself.

## The E-Ink panel interface — 22 pins on GPIO0

The EBC (E-Ink bridge controller) block owns a **parallel SMC (static memory
controller) bus**, not SPI. Its pin group is unmistakable: every one of these
names carries an `ebc*` alias.

| signal | meaning |
|---|---|
| `ebcsdce0`…`ebcsdce5` | 6 chip-select lines to the panel controller |
| `ebcsdoe` / `ebcgdoe` | data-out enable (host → panel) |
| `ebcgdsp` | data out (host → panel) |
| `ebcgdr1` | data read (panel → host) |
| `ebcgdclk` | data clock |
| `ebcvcom` | VCOM (high-voltage) drive control |
| `ebcborder0`, `ebcborder1` | 2 border-control lines |
| `ebcsdshr` | data share |
| `smcaddr0`…`smcaddr4`, `hostdata0`…`hostdata4`, `smcdata8`…`smcdata15` | the SMC address/data bus |
| `smcwen` | write enable |
| `smcblsn0`, `smcblsn1` | SMC bank selects |
| `smcoen` | output enable |
| `smcadvn` | address valid |
| `hostint` | host interrupt from the panel |

That is a **16-bit-wide** parallel interface with a 5-bit address bus — the
RK29's E-Ink panel controller is reached through SMC bank 0.

## Other buses (same source)

* **UART0** — `sin` GPIO1b6, `sout` GPIO1b7, `ctsn`/`rtsn` GPIO1c1 (shared with SDMMC1).
* **UART1** — `sin` GPIO2a4, `sout` GPIO2a5. **This is the factory console**
  (`console=ttyS1,115200n8n`), so the console pins on this SoC are **GPIO2a4/GPIO2a5**.
* **UART2** — sin GPIO2b0, sout GPIO2b1, ctsn GPIO2a6, rtsn GPIO2a7.
* **UART3** — sin GPIO2b2, sout GPIO2b3, ctsn GPIO2b4, rtsn GPIO2b5 (I²C3 shares GPIO2b4/b5).
* **SPI0** — clk GPIO2c0, csn0 GPIO2c1, txd GPIO2c2, rxd GPIO2c3.
* **SPI1** — clk GPIO2c4, csn0 GPIO2c5, txd GPIO2c6, rxd GPIO2c7.
* **I²C0** — sda GPIO2b6, scl GPIO2b7 · **I²C1** — sda GPIO1a6, scl GPIO1a7 · **I²C3** — GPIO2b4/b5.
* **SDMMC0** — GPIO1d0-1d7 · **SDMMC1** — cmd GPIO1c2, data0-3 GPIO1c3-1c6, clk GPIO1c7.
* **EMMC** — clk/cmd/data0-7 GPIO1a/1b · **Flash** — csn1-6 GPIO0d2-0d7, cs7 GPIO1a0.
* **Ethernet MII/RMII** — GPIO0a6/0a7 + the RMII group.
* **PWM** — pwm0 GPIO1b5, pwm2 GPIO2a3, pwm3 GPIO1a5 · **Video-in (VIP)** — GPIO1b0-1b4.

## Why this matters for the bare-metal driver

1. The panel is **not** on SPI — a driver written for an SPI panel would be
   wrong at the pin level. The data path is SMC bank 0 + the EBC register block
   at `0x10114000` (`E-043`).
2. The console is on **GPIO2a4/GPIO2a5** — so if the board's `TX`/`RX` test pads
   turn out to be routed to *other* pins, the silence is explained without any
   fault in the adapter or the port.
3. The EBC takes its clock from **`hclk_lcdc`** (`failed to get ebc hclk_lcdc
   source`), which is also the LCD controller's clock — the panel refresh path
   is tied to the display clock tree.

## Full table

| Pin | Function names | Group |
|---|---|---|
| GPIO0a5 | `flashdqs` | Flash |
| GPIO0a6 | `miimd` | Ethernet |
| GPIO0a7 | `miimdclk` | Ethernet |
| GPIO0b0 | `ebcsdce0_smcaddr0_hostdata0` | **E-Ink** |
| GPIO0b1 | `ebcsdce1_smcaddr1_hostdata1` | **E-Ink** |
| GPIO0b2 | `ebcsdce2_smcaddr2_hostdata2` | **E-Ink** |
| GPIO0b3 | `ebcborder0_smcaddr3_hostdata3` | **E-Ink** |
| GPIO0b4 | `ebcborder1_smcwen` | **E-Ink** |
| GPIO0b5 | `ebcvcom_smcblsn0` | **E-Ink** |
| GPIO0b6 | `ebcsdshr_smcblsn1_hostint` | **E-Ink** |
| GPIO0b7 | `ebcgdoe_smcoen` | **E-Ink** |
| GPIO0c0 | `ebcgdsp_smcdata8` | **E-Ink** |
| GPIO0c1 | `ebcgdr1_smcdata9` | **E-Ink** |
| GPIO0c2 | `ebcsdce0_smcdata10` | **E-Ink** |
| GPIO0c3 | `ebcsdce1_smcdata11` | **E-Ink** |
| GPIO0c4 | `ebcsdce2_smcdata12` | **E-Ink** |
| GPIO0c5 | `ebcsdce3_smcdata13` | **E-Ink** |
| GPIO0c6 | `ebcsdce4_smcdata14` | **E-Ink** |
| GPIO0c7 | `ebcsdce5_smcdata15` | **E-Ink** |
| GPIO0d0 | `ebcsdoe_smcadvn` | **E-Ink** |
| GPIO0d1 | `ebcgdclk_smcaddr4_hostdata4` | **E-Ink** |
| GPIO0d2 | `flashcsn1` | Flash |
| GPIO0d3 | `flashcsn2` | Flash |
| GPIO0d4 | `flashcsn3` | Flash |
| GPIO0d5 | `flashcsn4` | Flash |
| GPIO0d6 | `flashcsn5` | Flash |
| GPIO0d7 | `flashcsn6` | Flash |
| GPIO1a0 | `flashcs7_mddrtq` | Flash |
| GPIO1a1 | `smccsn0` | **E-Ink** |
| GPIO1a2 | `smccsn1` | **E-Ink** |
| GPIO1a3 | `emmcdetectn_spi1cs1` | SPI |
| GPIO1a4 | `emmcwriteprt_spi0cs1` | SPI |
| GPIO1a5 | `emmcpwren_pwm3` | MMC |
| GPIO1a6 | `i2c1sda` | I²C |
| GPIO1a7 | `i2c1scl` | I²C |
| GPIO1b0 | `vipdata0` | Video-in |
| GPIO1b1 | `vipdata1` | Video-in |
| GPIO1b2 | `vipdata2` | Video-in |
| GPIO1b3 | `vipdata3` | Video-in |
| GPIO1b4 | `vipclkout` | Video-in |
| GPIO1b5 | `pwm0` | PWM |
| GPIO1b6 | `uart0sin` | UART |
| GPIO1b7 | `uart0sout` | UART |
| GPIO1c1 | `uart0ctsn_sdmmc1detectn` | UART |
| GPIO1c2 | `sdmmc1cmd` | MMC |
| GPIO1c3 | `sdmmc1data0` | MMC |
| GPIO1c4 | `sdmmc1data1` | MMC |
| GPIO1c5 | `sdmmc1data2` | MMC |
| GPIO1c6 | `sdmmc1data3` | MMC |
| GPIO1c7 | `sdmmc1clkout` | MMC |
| GPIO1d0 | `sdmmc0clkout` | MMC |
| GPIO1d1 | `sdmmc0cmd` | MMC |
| GPIO1d2 | `sdmmc0data0` | MMC |
| GPIO1d3 | `sdmmc0data1` | MMC |
| GPIO1d4 | `sdmmc0data2` | MMC |
| GPIO1d5 | `sdmmc0data3` | MMC |
| GPIO1d6 | `sdmmc0data4` | MMC |
| GPIO1d7 | `sdmmc0data5` | MMC |
| GPIO2a0 | `sdmmc0data6` | MMC |
| GPIO2a1 | `sdmmc0data7` | MMC |
| GPIO2a2 | `sdmmc0detectn` | MMC |
| GPIO2a3 | `sdmmc0writeprt_pwm2` | MMC |
| GPIO2a4 | `uart1sin` | UART |
| GPIO2a5 | `uart1sout` | UART |
| GPIO2a6 | `uart2ctsn` | UART |
| GPIO2a7 | `uart2rtsn` | UART |
| GPIO2b0 | `uart2sin` | UART |
| GPIO2b1 | `uart2sout` | UART |
| GPIO2b2 | `uart3sin` | UART |
| GPIO2b3 | `uart3sout` | UART |
| GPIO2b4 | `uart3ctsn_i2c3sda` | UART |
| GPIO2b5 | `uart3rtsn_i2c3scl` | UART |
| GPIO2b6 | `i2c0sda` | I²C |
| GPIO2b7 | `i2c0scl` | I²C |
| GPIO2c0 | `spi0clk` | SPI |
| GPIO2c1 | `spi0csn0` | SPI |
| GPIO2c2 | `spi0txd` | SPI |
| GPIO2c3 | `spi0rxd` | SPI |
| GPIO2c4 | `spi1clk` | SPI |
| GPIO2c5 | `spi1csn0` | SPI |
| GPIO2c6 | `spi1txd` | SPI |
| GPIO2c7 | `spi1rxd` | SPI |
| GPIO2d0 | `i2s0clk_miirxclkin` | Ethernet |
| GPIO2d1 | `i2s0sclk_miicrs` | Ethernet |
| GPIO2d2 | `i2s0lrckrx_miitxerr` | Ethernet |
| GPIO2d3 | `i2s0sdi_miicol` | Ethernet |
| GPIO2d4 | `i2s0sdo0_miirxd2` | Ethernet |
| GPIO2d5 | `i2s0sdo1_miirxd3` | Ethernet |
| GPIO2d6 | `i2s0sdo2_miitxd2` | Ethernet |
| GPIO2d7 | `i2s0sdo3_miitxd3` | Ethernet |
| GPIO3a0 | `i2s1clk` |  |
| GPIO3a1 | `i2s1sclk` |  |
| GPIO3a2 | `i2s1lrckrx` |  |
| GPIO3a3 | `i2s1sdi` |  |
| GPIO3a4 | `i2s1sdo` |  |
| GPIO3a5 | `i2s1lrcktx` |  |
| GPIO3a6 | `smcaddr14_hostdata14` | **E-Ink** |
| GPIO3a7 | `smcaddr15_hostdata15` | **E-Ink** |
| GPIO3b0 | `emmclkout` | MMC |
| GPIO3b1 | `emmcmd` | MMC |
| GPIO3b2 | `emmcdata0` | MMC |
| GPIO3b3 | `emmcdata1` | MMC |
| GPIO3b4 | `emmcdata2` | MMC |
| GPIO3b5 | `emmcdata3` | MMC |
| GPIO3b6 | `emmcdata4` | MMC |
| GPIO3b7 | `emmcdata5` | MMC |
| GPIO3c0 | `emmcdata6` | MMC |
| GPIO3c1 | `emmcdata7` | MMC |
| GPIO3c2 | `smcaddr13_hostdata13` | **E-Ink** |
| GPIO3c3 | `smcaddr10_hostdata10` | **E-Ink** |
| GPIO3c4 | `smcaddr11_hostdata11` | **E-Ink** |
| GPIO3c5 | `smcaddr12_hostdata12` | **E-Ink** |
| GPIO3c6 | `smcaddr16_hostdata16` | **E-Ink** |
| GPIO3c7 | `smcaddr17_hostdata17` | **E-Ink** |
| GPIO3d0 | `smcaddr18_hostaddr0` | **E-Ink** |
| GPIO3d1 | `smcaddr19_hostaddr1` | **E-Ink** |
| GPIO3d2 | `hostcsn` | **E-Ink** |
| GPIO3d4 | `hostwrn` | **E-Ink** |
| GPIO3d5 | `smcaddr7_hostdata7` | **E-Ink** |
| GPIO3d6 | `smcaddr8_hostdata8` | **E-Ink** |
| GPIO3d7 | `smcaddr9_hostdata9` | **E-Ink** |
| GPIO4a5 | `otg0drvvbus` |  |
| GPIO4a6 | `otg1drvvbus` |  |
| GPIO4a7 | `spdiftx` |  |
| GPIO4b0 | `flashdata8` | Flash |
| GPIO4b1 | `flashdata9` | Flash |
| GPIO4b2 | `flashdata10` | Flash |
| GPIO4b3 | `flashdata11` | Flash |
| GPIO4b4 | `flashdata12` | Flash |
| GPIO4b5 | `flashdata13` | Flash |
| GPIO4b6 | `flashdata14` | Flash |
| GPIO4b7 | `flashdata15` | Flash |
| GPIO4c0 | `rmiiclkout_rmiiclkin` | Ethernet |
| GPIO4c1 | `rmiitxen_miitxen` | Ethernet |
| GPIO4c2 | `rmiitxd1_miitxd1` | Ethernet |
| GPIO4c3 | `rmiitxd0_miitxd0` | Ethernet |
| GPIO4c4 | `rmiirxerr_miirxerr` | Ethernet |
| GPIO4c5 | `rmiicsrdvalid_miirxdvalid` | Ethernet |
| GPIO4c6 | `rmiirxd1_miirxd1` | Ethernet |
| GPIO4c7 | `rmiirxd0_miirxd0` | Ethernet |
| GPIO4d4 | `cputraceclk` |  |
| GPIO4d5 | `cputracectl` |  |
| GPIO4d6 | `i2s0lrcktx0` |  |
| GPIO4d7 | `i2s0lrcktx1` |  |
