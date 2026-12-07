# EBC bring-up: what must happen before the controller can be written

**Scope.** Static analysis of the factory kernel only; nothing was executed (the
device is off). Offsets are **kernel-file offsets** (`VA = offset + 0xC0408000`),
the convention of `research/eink/EBC-FACTORY-DRIVER.md`. Kernel:
`research/device/rkflashtool/kernel-from-device.bin` (SHA-256 `8d4c01a8…74b5c`),
byte-identical to the one carved from the update package.

---

## §0 The one-paragraph answer

Before a single EBC register can be written, four things must be true, and the
factory establishes them in this order. **(1) Clocks.** The EBC's own domain is
the *EBOOK* pair — `HCLK_EBOOK`, `DCLK_EBOOK` — in the CRU's `CLKGATE3_CON` at
**0xFED00068**, bits **6** and **7**; the factory opens the LCDC and
display-matrix gates beside them (VERIFIED). **(2) The bus mux.**
`GRF[0xC0] |= 0x00C00000` = `0xFED080C0`, written by the board's `ebc_io_init`
and again by `ebc_power_on`, cleared by `ebc_power_off` (VERIFIED). **(3) The
panel's power.** GPIO 186 is active low, driven **low** by the board's
`rk29_backlight_io_init`; the e-paper rail is the TPS65185, enabled over I²C
with a 10 ms settle (VERIFIED). **(4) The controller's init registers** — the
five scan parameters and the window/DSP geometry — written **once**, at probe
time, right after the clocks come up (VERIFIED). Our kernel has (4) and the
per-frame refresh; it has **none** of (1), (2), (3).

---

## §1 The clocks

`ebc_clocks_enable` (file `0x19A53C`) opens **nine** clocks, one per entry of
the `struct clk` array the probe fills with `clk_get` (`0x19BD60`…`0x19BF90`).
Each `struct clk` carries a gate id at `+0x44`, decoded by the generic gate
writer `gate_mode` (file `0x34930`) as

```
register = (gate_id >> 5) * 4 + 0x5C      bit = gate_id & 0x1F
address  = 0x100000000 - 0x1300000 + register   →  0xFED00000 + register
```

so the CRU base is **0xFED00000** and the gate registers are `CLKGATE0..3_CON`
at `+0x5C`…`+0x68` (CORROBORATED with the tree's `cru.h`, quoted in
`research/rk29-reference/RK2918-PERIPHERAL-MAP.md`).

Eight of the nine land in `CLKGATE3_CON` (`0xFED00068`); `pd_display` has a
NULL enable callback (the PMU handles that domain). Gate id → bit:
`aclk_lcdc` `0x60`→0, `aclk_ddr_lcdc` `0x61`→1, `hclk_lcdc` `0x62`→2,
**`hclk_ebook` `0x66`→6**, **`dclk_ebook` `0x67`→7**, `aclk_disp_matrix`
`0x68`→8, `hclk_disp_matrix` `0x69`→9, `hclk_cpu_display` `0x75`→21.

**Polarity.** On enable `gate_mode` *clears* the bit (`bic`, file `0x34974`);
on disable it *sets* it (`orr`, `0x34978`). The neighbouring
`cru_set_soft_reset` (`0x349B4`) is the opposite — asserting reset *sets* its
bit — so the gate register is active-low: **0 = clock running** (VERIFIED for
the code, INFERRED for the silicon).

`dclk_ebook` is additionally re-parented to `general_pll` (`clk_set_parent`,
file `0x19BF08`) and set to **80 MHz** (`clk_set_rate`, `0x19BF14`; the rate
constant `0x04C4B400` is written by `set_epd_info`, `0x19D4DC`).

**Where those two numbers live.** The factory's own `dclk_ebook` object is at
file `0x4E3040` (`+0x08` name, `+0x44` gate id `0x67`). It carries, as bytes:

| offset | value | meaning |
|---|---|---|
| `+0x46` | `0x54` | the CRU register — **`CLKSEL16_CON`** |
| `+0x47` | `0x1F` | the divider's mask |
| `+0x48` | `0x0D` | the divider's shift — bits **17:13** |
| `+0x4A` | `0x03` | the source's mask |
| `+0x4B` | `0x0B` | the source's shift — bits **12:11** |
| `+0x4C` | file `0x4E41B0` | the parent table |

The rate function (`0x347FC`) computes `parent / (field + 1)` — a **plain
divider**, not a shift; the set-rate (`0x34854`) searches for the first field
whose rate fits under the target. The parent table reads
`codec_pll, ddr_pll, general_pll, arm_pll`, so the source field is an **index
into that table**, and the factory's choice — `general_pll` — is **2**. The
`clk_set_parent` body (`0x356E4`) writes exactly that index, read-modify-write.

⇒ On board68 the selector read `CLKSEL16 = 0x0231_C01C`: source **0**
(`codec_pll`, an audio PLL in the tens of MHz) and divider **14** (÷15). That
is the few-MHz pixel clock the 28.7-second frame measured. The general PLL's
own word (`GPLL_CON`, `CRU + 0x0C`) is
`24 MHz × (FBDIV+1) / (POSTDIV+1) / 2^OD` (file `0x35198`), and the board's
own timer measurement — 74.856 MHz, 2.08× the factory's nominal 36 MHz — puts
it at **1.2 GHz ÷ 16 = 75 MHz**; ÷15 is then **80 MHz**, exactly the factory's
request. `VERIFIED` (the descriptor and both formulas) / `INFERRED` (the
1.2 GHz reading of the timer measurement).

**Correction to the project.** `crates/platform-rk29/src/backend.rs:194` says
the EBC block needs the "`aclk_lcdc`/`hclk_lcdc` domain". Those are the
**LCDC's** gates (window `0x1010C000`). The EBC's own bus clock is
`hclk_ebook` (bit 6), its pixel clock `dclk_ebook` (bit 7) — the tree's enum
names them `CLK_GATE_HCLK_EBOOK`/`CLK_GATE_DCLK_EBOOK` (CORROBORATED).
`MmioBackend`'s safety contract names the wrong domain.

---

## §2 The GRF mux

The register is `GRF base 0xFED08000 + 0xC0` = **0xFED080C0**
(`board::GRF_BASE + GRF_EBC_MUX_OFFSET`, already in the crate).

* `ebc_io_init` (file `0x40064`): RMW `|= 0x00C00000`, store at `0x40078`, then
  `printk("rk29_ebc io mux set ok!\n", value)`.
* `ebc_power_on` (`0x40094`): the same `|=` at `0x400A4`.
* `ebc_power_off` (`0x40158`): `&= ~0x00C00000` at `0x401F0`.

All three are **board hooks**, carried in the board's EBC platform data (file
`0x4E5440` `ebc_io_init`, `0x4E5448` `ebc_power_on`, `0x4E544C`
`ebc_power_off`, `0x4E5450`/`0x4E5454` the two vcom hooks, and `0x4E5458`/
`0x4E545C` the `"ebc reg"` window `0x10114000..0x10117FFF`). The EBC driver
never writes the GRF itself.

**Order.** The mux is set by the board's io/power path before the EBC driver
touches the controller; the clocks are opened in the probe (`0x19BFE0`)
*before* the first EBC register write (`0x19C06C`). Which of the two comes
first is INFERRED — the initcall levels (`__initcall_rk29fb_init5` before
`__initcall_rk29_ebc_init6`) put the board io path first. **No other GRF
register is touched for the EBC.**

---

## §3 The panel's power and reset

There is **no separate EBC reset line** anywhere in the factory driver; the
panel's source/gate/reset pins are internal to the TPS65185.

* **GPIO 186** (`RK29_PIN5_PD2`, board name `"backlight ctr"`) is *shared* with
  the backlight driver. `rk29_backlight_io_init` (file `0x40460`) requests it
  and drives it **low** (`0x404A8`) — the active-low "panel powered" state.
  `ebc_power_off` drives it **high** at `0x401C0`.
* **GPIO 152** (`FB_LCD_CABC_EN_PIN`): requested and driven low by
  `rk29_fb_io_init` (`0x40298`, `0x402D4`); high in `ebc_power_on` (`0x400DC`),
  low again in `ebc_power_off` (`0x4022C`).
* **GPIO 209** (`papyrus-vcom-ctl`): high in `ebc_power_on` (`0x40104`), low in
  `ebc_power_off` (`0x4027C`).
* **GPIO 217** (`papyrus-pwr`, TPS65185 enable) is driven by
  `papyrus_hw_power_req` (file `0x1A4570`, `0x1A4590`), then **`msleep(10)`**
  (`0x1A4598`), then I²C to the chip at `0x68`: register `0xAF` = `0x01`, then
  `0xAF` with bit `0x50` cleared. Power-off writes `0xAF` = `0x6F`, sleeps
  `papyrus->delay`, then clears bit `0x20`.

`ebc_power_set(dev,1)` (file `0x19D18C`) runs: `wake_lock` → **write EBC
register `0x04` = `0x00E16403`** (`0x19D240`) → `tps65185_power_set(1)`
(`0x19D244`). The controller register is written *before* the panel's rail is
up. Power-off is the mirror image — `tps65185_power_set(0)` (`0x19D354`) →
`ebc_clocks_disable` (`0x19D378`) → `wake_unlock`.

The only delay on the power-up path is that 10 ms; the 8 ms/4 ms
`usleep_range` pair is in the **dead** non-TPS65185 branch
(`is_use_tps85185()` = `mov r0,#1; bx lr`, file `0x19D538`).

---

## §4 The full sequence our kernel would have to perform

| # | step | evidence | project state |
|---|---|---|---|
| 1 | Clear `CLKGATE3_CON` bits 6,7 at `0xFED00068` (factory also opens 0,1,2,8,9,21) | `0x34930`, `0x19A53C` | **done** — `bringup::bring_up_ops` (board68) |
| 2 | Set `dclk_ebook` = 80 MHz from `general_pll` | `0x19BF08`, `0x19BF14` | **done** — `bringup::program_ebook_clock` (board69) |
| 3 | `GRF[0xC0] |= 0x00C00000` (`0xFED080C0`) | `0x40078`, `0x400A4` | **missing** — constant only |
| 4 | GPIO 186 low, GPIO 152 low, GPIO 209 high | `0x404A8`, `0x402D4`, `0x40104` | **missing** — no GPIO layer |
| 5 | TPS65185 on: GPIO 217 + I²C `0x68` reg `0xAF`, `msleep(10)` | `0x1A4570`…`0x1A4598` | **missing** — no I²C layer |
| 6 | EBC init: `0x0C`…`0x1C`, `0x50`=`0xFFFF`, `0x20`, `0x2C`…`0x38`, `0x50`=`0xFFFF` | `0x19C06C`, `0x19C080` | **implemented** — `PanelScan::tb176fl()`, `WinDsp::tb176fl()` (`ebc.rs:305`, `:375`) |
| 7 | Per frame: `0x08`, `0x24`/`0x28`, `0x00`, `0x3C`, `0x50`=`0xFFFF`; `0x04`=`0x00E16403` at power-on; IRQ-47 wait | `0x19AE1C`, `0x19AE4C` | **mocked HAL only** — `MmioBackend` never constructed |
| 8 | Frame end: `ebc_power_set(dev,0)` (TPS65185 off, clocks off) | `0x19A88C` | **missing** |
| 9 | Per-frame `ebc_clocks_enable` at the head of the frame | `0x19AD74`, `0x19A72C` | **missing** |

The factory's ordering constraint that survives all of this: **clocks and mux
before the first register write**; the scan and window blocks are written
**once at probe**, not per refresh.

---

## §5 Open questions

* The **DSP RAM payload** (`base + 0x1000`, 4 KiB) is still unknown; the
  factory copies the waveform there and our driver never writes it.
* Which of the nine gates are *strictly* required for register access — the
  factory opens all of them; the minimum is untested (the device is off).
* `pd_display` has no CRU enable callback; the display power domain is
  presumably the PMU's business (`0xFEF00000`), but how is unresolved.
* Whether the controller needs a reset pulse of its own (no reset line was
  found), and the mux-vs-clock order, has never been seen on hardware.
* Our kernel has **no** CRU, GRF, GPIO or I²C layer; steps 1–5 are net-new
  code, not a port.

---

## §6 Reproducing this

```
tools/kernel-recover/recover_factory_kernel.py <the .img> /tmp/out   # then capstone, ARM mode
```

Clock tables: `struct clk` array at file `0x4E2FF0`…`0x4E4030`, clkdev table
at `0x4E0A40`…`0x4E15A8`. The EBC driver's operation table is at file
`0x4FBC94`: `+0x00` `ebc_panel_scan_set`, `+0x04` `ebc_win_dsp_set`, `+0x08`
`ebc_border_set` (never called), `+0x0C` `ebc_power_set`, `+0x10`
`ebc_dsp_ctl_set`, `+0x14` `ebc_image_addr_set`.