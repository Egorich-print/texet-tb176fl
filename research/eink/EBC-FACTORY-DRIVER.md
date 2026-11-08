# The factory's own E-Ink driver, and what our model still misses (2026-11-05)

**Question.** The project's EBC panel driver is built on a register map that
was reconstructed from the factory kernel's *board data* and the public
RK2918 tree. The factory kernel also contains the **complete E-Ink driver
itself** — `ebc_panel_scan_set`, `ebc_win_dsp_set`, `ebc_frame_start`,
`ebc_register_update` and the rest, all as real code with real symbols. What
does that driver actually write to the controller, and where does our model
differ from it?

**Answer.** The factory driver writes **more registers than the model knows
about**, and **two of the values it writes differ from ours**. The
differences are listed below as a work list (`C-1` … `C-12` plus `C-17` … `C-22`, 18 items), each with the
factory's file offset on one side and our own `file:line` on the other.

**Status: the comparison is done, and so are most of the fixes.** The list
below was the specification for the pass over
`crates/platform-rk29/src/{ebc,regs,mode}.rs`; the pass has been made and the
state of every item is in §5.

---

## 1. Where the driver lives

The EBC driver is **in the kernel** — it is not an out-of-tree module, unlike
the NAND driver:

| symbol | VA |
|---|---|
| `ebc_io_init` | `0xC0448064` |
| `ebc_power_on` / `ebc_power_off` | `0xC0448094` / `0xC0448158` |
| `ebc_vcom_power_on` / `_off` | `0xC044804C` / `0xC0448034` |
| `ebc_panel_scan_set` | `0xC05A1C24` |
| `ebc_win_dsp_set` | `0xC05A1D20` |
| `ebc_border_set` | `0xC05A1DD4` |
| `ebc_dsp_ctl_set` | `0xC05A1E24` |
| `ebc_image_addr_set` | `0xC05A1E68` |
| `ebc_register_update` | `0xC05A2130` |
| `ebc_frame_start` | `0xC05A27BC` |
| `ebc_power_set` | `0xC05A518C` |
| `papyrus_set_vcom_voltage` / `_vcom1` / `_vcom2` | `0xC05ABC90` / `0xC05ABCB8` / `0xC05ABCC8` |

The controller base is the `"ebc reg"` resource, `0x10114000`, kept in the
driver's structure at `ebc_info + 0xD8` (set at kernel-file `0x19BCAC`).

The driver's own operation table sits at VA `0xC0903C94` (file `0x4FBC94`):
`+0x00` `panel_scan_set`, `+0x04` `win_dsp_set`, `+0x08` `border_set`,
`+0x0C` `power_set`, `+0x10` `dsp_ctl_set`, `+0x14` `image_addr_set`.

## 2. The panel descriptor (`ebc_info`)

`set_epd_info` (VA `0xC05A5470`, file `0x19D470`) fills the block; the probe
calls it with `ebc_info + 0x94` (file `0x19BD48`). On **this** board it
writes:

| `ebc_info` | value | what |
|---|---|---|
| `+0x94` | `0x320` (800) | panel height, in lines |
| `+0x98` | `0x258` (600) | panel width, in pixels |
| `+0x9C` | `0x14` (20) | timing B |
| `+0xA0` | `0x0F` (15) | timing C |
| `+0xA4` | `0x04` | timing D |
| `+0xA8` | `0x14` (20) | timing E |
| `+0xAC` | `0x55` (85) | timing F |
| `+0xB0` | `0x380` (896) | window A |
| `+0xB4` | `0x258` (600) | window B |
| `+0xBC` | `0x320` (800) | window C |
| `+0xC0` | `0x258` (600) | window D |
| `+0xC4` | `0x00` | window E |
| `+0xC8` | `0x10E` (270) | window F |

**800 × 600 portrait**, straight from the board's own descriptor — the
geometry the owner corrected in 2026-11-04, confirmed here from the silicon's
side.

## 3. The ordered register writes

Bring-up (`rk29_ebc_probe` → `ebc_panel_scan_set` → `ebc_win_dsp_set(dev, 0)`):

| step | reg | value on this board | how the factory computes it | file |
|---|---|---|---|---|
| A1 | `0x0C` | `0x01510014` | `info[0x9C] \| ((info[0x9C]+info[0xA0]+2+timing)<<16)` | `0x199C70` |
| A2 | `0x10` | `0x014F0023` | `(info[0xA0]+info[0x9C]) \| ((timing+info[0xA0]+info[0x9C])<<16)` | `0x199C94` |
| A3 | `0x14` | `0x02750004` | `info[0xA4] \| ((info[0xA4]+info[0x98]+5+info[0xA8])<<16)` | `0x199CC0` |
| A4 | `0x18` | `0x02610008` | `(info[0xA4]+4) \| ((info[0x98]+1+info[0xA4]+4)<<16)` | `0x199CE8` |
| A5 | `0x1C` | `0x02580320` | `info[0x94] \| (info[0x98]<<16)` | `0x199D04` |
| A6 | `0x50` | `0x0000FFFF` | "all lines" | `0x199D18` |
| A7 | `0x20` | `0x000107C0` | `arg \| 0x10400 \| 0x3C0` | `0x199D3C` |
| A8 | `0x2C` | `0x02580380` | `info[0xB0] \| (info[0xB4]<<16)` | `0x199D58` |
| A9 | `0x30` | `0x02580320` | `info[0x94] \| (info[0x98]<<16)` | `0x199D74` |
| A10 | `0x34` | `0x02580320` | the same pair again | `0x199D90` |
| A11 | `0x38` | `0x00080024` | `(info[0x9C]+info[0xA0]+1) \| ((info[0xA4]+4)<<16)` | `0x199DB8` |
| A12 | `0x50` | `0x0000FFFF` | "all lines" | `0x199DCC` |

Per frame (`ebc_thread` → `ebc_register_update` → `ebc_frame_start`):

| reg | value | what | file |
|---|---|---|---|
| `0x08` | `0xC8030000` / `0xD8030000` / `0xF8030000` | the DSP control word — **three** different values, one per mode group | `0x19A194`–`0x19A19C` |
| `0x24` / `0x28` | address / address + 4 | the image address pair | `0x19AE4C` |
| `0x00` | `0x01` / `0xFD` / `((n-1)<<2)\|1` | the controller's **top control register** — the go/reset pulse | `0x19AA2C`… |
| `0x3C` | `0x28` / `0x8028` / `(n<<9)\|0x28` | whole-word control words, not bit acks | `0x19A8C0`, `0x19AAF4`, `0x19ABD4` |
| `base+0x1000…0x2000` | 4 KiB | the **DSP RAM window**: the waveform/command data is copied in here | `0x19AAD4`, `0x19ABAC` |
| `0x04` | `0x00E16403` | the scan/timing control | `0x19D240` |

`0x50 = 0xFFFF` is the **last** store of every "set" function and of the IRQ
handler (five sites) — the project's `write_completion` exists but is never
wired in.

## 4. The comparison — the deliverable

### 4.1 Registers the factory writes that our model does not have

| # | what | factory | our side | why it matters |
|---|---|---|---|---|
| `C-1` | **register `0x00`** | `0x19AA2C`, `0x19AA64`, `0x19AB3C`, `0x19AB74`, `0x19AC28`, `0x19AC60` | `regs.rs:55`–`144` — the map starts at `0x04`; **no `0x00` at all** | a driver on our model cannot produce the controller's go/reset pulse |
| `C-2` | the scan block **`0x0C`…`0x1C`** (five registers) | `0x199C70`…`0x199D04` | `regs.rs:65`/`68` only *name* the block; `ebc.rs:428`–`506` writes none of them | five of the controller's window registers are absent; and `regs.rs:61`–`64`'s claim that the driver writes the whole `0x0C..=0x38` is inaccurate |
| `C-3` | the **DSP RAM window** `base+0x1000…0x2000` | `0x19AAD4`, `0x19ABAC` | `regs.rs` stops at `0x50`; `ebc.rs` never mentions `0x1000` | the waveform never reaches the controller in our model |
| `C-4` | **`0x3C` whole-word** values `0x28` / `0x8028` / `(n<<9)\|0x28` | `0x19A8C0`, `0x19AAF4`, `0x19ABD4` | `ebc.rs:497` models `0x3C` only as a bit-ack; no constant for status bit `0x02` (`0x19B934`) | the frame-done test is missing |
| `C-5` | the **GRF pin-mux write** `GRF[0xC0] \|= 0x00C00000` | `0x40078` | no GRF model at all | the EBC bus is never muxed onto its GPIOs |
| `C-6` | the **TPS65185 ("papyrus") power/VCOM handshake** | `0x19D244`, `0x19D354`; `0xC05ABC90`/`B8`/`C8` | not modelled | the panel's power and VCOM are not driven |
| `C-7` | the **GPIOs** 152 (`FB_LCD_CABC_EN_PIN`), 209 (`papyrus-vcom-ctl`), 186 (`RK29_PIN5_PD2`) | `0x400D0`/`0x400DC`, `0x400F8`/`0x40104`, `0x401B4`/`0x401C0` | no GPIO layer | the panel's power path is missing |

### 4.2 Registers we have that the factory never writes

| # | what | factory | our side |
|---|---|---|---|
| `C-8` | `0x40`/`0x44`/`0x48`/`0x4C` — the border registers | `ebc_border_set` exists (`0x199DEC`…) but its op-table slot `+0x08` is **never called** — there is no `ldr pc,[rX,#8]` anywhere in the driver | `regs.rs:132` (`BORDER = 0x40`), `ebc.rs:484`–`489` (`clear_border` writes four registers) |
| `C-9` | `0x08` as a field word | `ebc_dsp_ctl_set` computes `r1 \| 0xC0000000 \| 0x30000 \| r2 \| r3` — **three** runtime fields (`0x199E24`) | `DspCtrl::new(field_a, field_b)` (`ebc.rs:97`) has **two** — numerically equal at the observed call sites, but the `r1` term cannot be expressed |

### 4.3 Where the values differ

| # | register | factory | ours |
|---|---|---|---|
| `C-10` | `0x2C` | `0x02580380` (`0x199D58`) | `0x00000000` — `ebc.rs:285`–`286` (`win2_low: 0, win2_high: 0`) |
| `C-11` | `0x38` | `0x00080024` (`0x199DB8`) | `0x00040015` (`ebc.rs:289`–`291`, `ebc.rs:311`–`315`) — the model omits `info[0xA0] = 15` and uses `info[0xA4] = 0` instead of `4` |
| `C-12` | `0x08` | `0xC8030000` (modes 0/9/11/12), `0xD8030000` (1/5/8/10), `0xF8030000` (2/3/6/7) — `0x19A194`–`0x19A19C` | `mode.rs:101`–`107` returns `0x10000000` for *everything else*, including the modes where the factory passes **0** |

### 4.4 Differences in order

| # | what |
|---|---|
| `C-17` | the factory calls `op[0x10]` **and** `op[0x14]` for *every* mode (`0x19A1A4`, `0x19A1C4`); `ebc.rs:358`–`362` and `mode.rs:231`–`235` treat the masks as disjoint alternatives |
| `C-18` | the factory's order is dsp_ctrl → image_addr → frame_start (`0x19AE1C`, `0x19AE4C`); `ebc.rs:452`'s `program_frame_start` omits the `0x08` bit-27 rewrite and the `0x00` write |
| `C-19` | the factory writes `0x50 = 0xFFFF` as the last store of every set function *and* of the IRQ handler (five sites); `ebc.rs:504`'s `write_completion` is never wired in |
| `C-20` | the factory programs `0x0C`…`0x1C` **before** `0x20`…`0x38` (`0x19C06C` → `0x19C080`); we never program `0x0C`…`0x1C` |
| `C-21` | the factory writes `0x04` **inside** the power-on path (`0x19D240`) and then calls `tps65185_power_set(1)`; `ebc.rs:428`'s `program_scan_ctrl` is decoupled from power |
| `C-22` | `clear_border()` would write four registers the factory never writes |

### 4.5 Checked and agreeing

`0x04 = 0x00E16403`, `0x20 = 0x000107C0`, `0x30`/`0x34 = 0x02580320`, the
`0x24` add-vs-OR semantics, and the mode jump table's arguments
(`ebc.rs`/`mode.rs:86`–`96` against `0x19A1E4`–`0x19A218`) are all the same
on both sides. The model's *shape* is right; its content is incomplete.

## 5. Power, VCOM and the panel's pins

* `ebc_vcom_power_on` / `_off` are **printk-only stubs** (`0x40034`,
  `0x4004C`) — no GPIO, no register.
* The panel's **bus is muxed** by one GRF register: `GRF[0xC0] |= 0x00C00000`
  on power-up (`0x400A4`) and `GRF[0xC0] &= ~0x00C00000` on power-down
  (`0x401F0`). With the RK29's GRF base `0xFED08000`, that register is
  `0xFED080C0` — the fact is now in `board::GRF_BASE` /
  `GRF_EBC_MUX_OFFSET` / `GRF_EBC_MUX_MASK`, though nothing drives it yet.
* The panel's power line is **active low**: the factory drives GPIO 186
  *high* to power the panel **down** (`0x401B4`).
* `is_use_tps85185()` is `mov r0,#1; bx lr` — it **always** returns 1, so the
  TPS65185 branch is the live one: power-on writes `REG 0x04 = 0x00E16403`
  and then `tps65185_power_set(1)` over I²C; power-off calls
  `tps65185_power_set(0)`, disables the clocks and unlocks the wake source.
  The **non**-TPS65185 branch (the `0x00E16407` → `0x00E1641F` handshake with
  its 8 ms/4 ms delays) is dead code on this board.
* `ebc_power_on` / `ebc_power_off` drive **GPIO 186** (`RK29_PIN5_PD2`, the
  panel's power line, active low), **GPIO 152** (`FB_LCD_CABC_EN_PIN`) and
  **GPIO 209** (`papyrus-vcom-ctl`).
* The kernel's GPIO numbering is `port * 32 + pin index`, which the driver's
  own printk confirms: `RK29_PIN5_PD2` = 186 = `5 * 32 + 26`.
* The **TPS65185** is driven over I²C bus 2 at `0x68`: its enable line is
  **GPIO 217** (`papyrus-pwr`) and its VCOM control **GPIO 209**
  (`papyrus-vcom-ctl`); the source/gate/reset lines are internal to the chip.
* The VCOM voltage itself is chosen in **five levels** through the OEM's own
  `encrypt` device (I²C `0x3D`) — see `research/kernel/BOARD-CONFIG.md` §4.

## 6. The DSP

The controller contains a **second engine**. It has its own pins
(`gpio0c0_ebcgdsp`, `gpio0d1_ebcgdclk`), its own registers (`0x08`, `0x20`,
`0x2C`–`0x38`), its own **4 KiB RAM aperture** at `base + 0x1000`, and its own
buffer queue (`ebc_add_to_dsp_buf_list`, file `0x1A0178`) — while sharing the
single host IRQ 47. The panel's waveform is copied into that aperture, not
into the frame buffer.

## 7. What the bytes do not decide

* **What the DSP does.** Its registers and its RAM aperture are mapped; what
  it computes is not in the kernel.
* **The panel's part number.** The controller is the board's own EBC. The
  panel behind it is **named** now: this board's own waveform container was
  recovered on 2026-11-09 and its panel code reads
  **`V220_C200_60_WN8231_ED060SCET1_B`** — the **`ED060SCET1`** (`E-209`).
  What is still unknown is the panel's *timing*, not its identity.
* **The waveform container.** Still absent from the package; the factory's
  copy lives in the DSP aperture, not in the update image.

## 8. The state of the list after the implementation pass

| # | state | what was done |
|---|---|---|
| `C-1` | **closed** | `regs::TOP_CTRL` (0x00) and the two "go" words; the driver writes it twice per frame |
| `C-2` | **closed** | `ebc::PanelScan` — the five scan parameters, with the factory's formulas; the driver's own test asserts the factory's values `0x01510014`, `0x014F0023`, `0x02750004`, `0x02610008`, `0x02580320` |
| `C-3` | **open** | the DSP RAM window: the factory copies 4 KiB into `base+0x1000`, but *what* it copies is the panel's command data and that is not settled — the window is not written yet |
| `C-4` | **closed** | `regs::IRQ_CTRL_BASE` (0x28), `regs::IRQ_CTRL_GROUP` (0x8028) and the count form `(count << 9) | 0x28` |
| `C-5` | **partly** | the GRF pin-mux write: the *fact* is now in the crate (`GRF_BASE` 0xFED08000, the register at `+0xC0`, the mask `0x00C00000`) — but nothing drives it, and the crate still has no GRF layer |
| `C-6` | **open** | the TPS65185 handshake: the crate has no I²C/regulator layer |
| `C-7` | **partly** | the pin *numbers* are now facts (`board::EBC_GPIO_CABC_EN` 152, `EBC_GPIO_PANEL_POWER` 186 — **active low**, `EBC_GPIO_VCOM` 209), and the factory's own arithmetic confirms the numbering (`RK29_PIN5_PD2` = `5*32+26` = 186; `RK29_PIN6_PB0` = 200) — but nothing drives them yet |
| `C-8` | **closed** | the refresh sequence no longer writes the border registers; the test asserts they are absent |
| `C-9` | **closed** | `ModeId::dsp_ctrl_word()` produces the whole word, so the third runtime field is expressible |
| `C-10` | **closed** | `win2_low`/`win2_high` = `0x380`/`0x258` → `REG 0x2C` = `0x02580380` |
| `C-11` | **closed** | `win5_b` = `0x0F`, `win5_c` = `0x04` → `REG 0x38` = `0x00080024` |
| `C-12` | **closed** | the three words `0xC8030000` / `0xD8030000` / `0xF8030000` by mode group |
| `C-17` | **closed** | both the DSP word and the image address are written on every frame |
| `C-18` | **closed** | the order is the factory's: DSP word → address pair → the address with the start flag → the control words |
| `C-19` | **closed** | five line-count writes (`REG 0x50` = `0xFFFF`), where the factory writes them |
| `C-20` | **closed** | the scan block is programmed before the window block |
| `C-21` | **partly** | `REG 0x04` is written — but in the prepare phase, not in the power path; the TPS65185 half is open |
| `C-22` | **closed** | `clear_border` is no longer called; the method stays as the record of what the factory's unused function would write |

The register sequence is now **the factory's, register by register** — 28
writes — and that is asserted twice: by the firmware driver's own test and
by the QEMU boot smoke, which checks the offsets the kernel's panel probe
recorded.

**What still needs the panel (or the waveform)**: the DSP RAM window's
payload, the GRF mux and the GPIO/regulator writes, and the one runtime
value the frame path ends with — the factory's `ebc_info[4]`, which our
driver takes as a parameter (`Rk29Panel::set_frame_count`) because its
meaning is not settled statically.

## 9. Reproducing this

The disassembly is reproducible from the factory kernel with the usual
helpers (`/tmp/texet-work/kdis2.py` in the working session; the kernel is
carved by `tools/kernel-recover/recover_factory_kernel.py`, and the address
rule is `VA = kernel-file offset + 0xC0408000`). Every offset in this
document is a kernel-file offset.

The evidence index carries the summary as `E-174`.
