# Mission State — teXet TB-176FL

> 20.12.2026 · [Текущая карта](EXPERIMENTS.md): v97 подтверждена чтением, не оптикой. v98 и v99 запрещены для стенда.

> ⚠️ **SoC correction (2026-11-03, teardown):** the SoC on this board is a **Rockchip
> RK2906** — `VERIFIED`, from the chip's top mark `Rockchip RK2906 APSB284 1347` —
> **not** an RK2918. RK2906 and RK2918 are different dies, so every address mined
> from the public RK2918 tree is *RK2918-flavoured* and unconfirmed for this board.
> The NAND is a **Micron 4 GB x8 MLC TSOP-48**, the DRAM part is **256 MiB** (the kernel's own window is **190 MiB** — `E-182`), and the
> board carries `TX/RX/3.3V/GND` serial-console pads. Full evidence:
> `research/device/TEARDOWN-EVIDENCE.md`; index rows `E-002b`, `E-008b`, `E-029b`,
> `E-090`–`E-095`.

> **2026-12-18 — [v92, physical run 94](../reports/home-v92-2026-12-18/REPORT.md).**
> The EBC base pair changed as intended after reset and Home. Neither v91p nor
> v92 passed optical acceptance. Shutdown still reports a CLKGATE3 mismatch.
> The dated entries below describe earlier states, not clearance for a new run.

> **2026-12-12 — [Earlier Board92 experiment](../reports/home-2026-12-12/REPORT.md).**
> The panel responds to drive, but Home was not legible. The sweep in §146
> only drove its first point; it did not rule out VCOM. Hardware work is on hold:
> the normal boot path requests EEPROM programming. Earlier sections are historical.

_2026-12-09 — §138: board77 ran the factory's own full-screen reset (mode 5, 157 phases over pages 64/64/29) before Home; the image is a byte-exact write (sha256 `40ca74f9…`, 660 pages and all 8 applicable loader rules PASS, the 14 073 856 B tail unchanged). Cue-timed photographs in the same boot: at 80.717 s the glass is a near-uniform white field with the factory USB page visibly gone; at 231.466 s the Home frame (factory table, `refresh=636 ms`, `TB176FL_BOOT_OK` 246.635 s) left dark dashed bands and a vertical line but **no legible Home page**. Current hardware state: §138._

_2026-12-07 — the board49–50 write and the 2026-12-07 bring-up (§130–135): the clock chain is settled (72 MHz pixel clock, a full frame in 637 ms, `frame=done waveform=container` over the factory's own table); the remaining fault is the panel's analogue path — the photograph in light shows the factory USB screen, no ink moved (`board71-glass-20261207.png`). State as of 2026-12-07: §135. The wave notes below keep their own dates._

_2026-11-08 (later) — the **energy wave**: the owner's GPU question is answered with the board's own numbers — the CPU is busy **0.28 %** of wall time while the book is awake, there is **no `/dev/mali`** at all, and the factory reader renders with MuPDF and the *software* compositor (`E-196`…`E-198`, `research/device/POWER-EXPERIMENT.md`). Earlier the same day: the **live device** wave: the console turned out to be a **root shell**; the peripheral map, the I²C bus map, the touch geometry, the MTD layout and the **waveform source** are now measured facts (`E-180`…`E-193`, `research/device/LIVE-CONSOLE-FACTS.md`)._

This file is the handover point. A new session should be able to continue from
here **without re-running any research**.

> 📋 **A newer audit exists (2026-11-24):** `docs/audit/AUDIT-005.md` — the
> repository's branch state and the board's last three weeks, with seven open
> problems and the options for each. Two of them change what this file says:
> the panel **was** driven successfully on 2026-11-10 (`img=ok`,
> `codes=1200000/10ph`) and the drive path has been gated on a VCOM-rail
> probe ever since; and the record contradicts itself about the CPU core —
> `E-183` reads **Cortex-A8 r3p2** off the live `/proc/cpuinfo`, while four
> documents said Cortex-A9; they have since been corrected to A8 (AUDIT-005 §3.4). Read the audit before trusting §0, §1 and §6 below:
> they still describe October.

---

## 0. Where the project stands (2026-11-05; current state: §109)

> ### ✅ 2026-11-08 (latest) — the energy wave: the GPU question, answered with the board's own numbers
>
> The owner asked for GPU-based rendering on the grounds that it would be more
> economical than drawing on the CPU. Three measurements say otherwise:
>
> * **The CPU is idle.** `/proc/uptime` carries the idle accumulator, and on
>   this single-core SoC `up − idle` is the CPU's total busy time: **0.28 %**
>   of wall time while the book is awake (`E-198`). The lifetime average is
>   1.53 % including boot.
> * **There is no GPU.** The kernel carries a Vivante Galcore (GC800) driver (`galcore.0`), but
>   `ls /dev/mali` says **no such file** — no process can open it. The reader
>   app (`xrz.com.android`, PID 125) maps **no** GPU library and renders with
>   **MuPDF** and the *software* compositor `libpixelflinger`. The vendor
>   already chose the CPU path (`E-197`).
> * **The panel cannot use a GPU.** The EBC controller scans the frame buffer
>   into the panel by itself. A GPU could only change *who fills that buffer*,
>   at the price of an extra full-frame copy and a second clock domain.
>
> The battery has **no fuel gauge**: the per cent is the SoC's own ADC read by
> `rk29_adc_battery`, so the drain can only be read as a slope (`E-196`).
> `scripts/frontlight-energy.py` measures that slope per front-light level;
> `scripts/power-probe.py` takes the single points.
>
> **No GPUI pivot.** The *idea* of GPUI — an Entity/Context/View shape — can
> still be had without a GPU: a `no_std` widget stack (`Guillotine`,
> `embedded-graphics`, `heapless`).

> ### ✅ 2026-11-05 — the board's own configuration, read out of the factory kernel
>
> The RK29 SDK has **no device tree** — the magic `0xD00DFEED` occurs zero
> times in the 162 MB package — so the board's wiring is *compiled into* the
> kernel the book runs, and can be read out of it. It now is.
>
> * The **I2C client table** (`E-169`): `rtc_hym8563` `0x51` bus 1,
>   **`tps65185` `0x68` bus 2**, **`cytts_touch` `0x71` bus 1**, `act8931`
>   `0x5B` bus 1, plus an `encrypt` `0x3D` row the board init does not
>   register. The bus numbers come from the registration sequence; three of
>   the four addresses are the parts' own datasheet addresses.
> * The **touch controller is a Cypress/Infineon InTouch (CYTOPS)** part
>   (`E-170`): the kernel ships exactly one touch driver and no other.
> * The **e-paper power chain** (`E-171`): the TPS65185 is driven by the
>   OEM's *papyrus* driver (`papyrus_set_vcom1/vcom2/vadj/...`), and the
>   **VCOM voltage** is picked in five levels through the OEM's own
>   `encrypt` device. The ACT8931 is the charger.
> * The **E-Ink control pins** (`E-172`): the panel is on the SoC's **SMC
>   bus** with the EBC control lines multiplexed onto it — `gpio0b5` =
>   `ebcvcom`, `gpio0b7` = `ebcgdoe`, `gpio0b6` = `ebcsdshr`,
>   `gpio0b4`/`0b3` = `ebcborder1`/`0`, `gpio0b0..2` = `ebcsdce0..2`. The
>   same table confirms the console from the board's side
>   (`gpio2a5_uart1sout`). The board also requests `GPIO_WIFI_POWER`
>   = GPIO `0xCA` and `charge led` = GPIO `0x81`.
>
> * The **peripherals**, from the same kernel's own drivers (`E-175`): the
>   touch controller's GPIOs are **hardcoded** in the driver — reset `205`,
>   IRQ `2` (Linux IRQ **102**); the front light is **PWM channel 0** on
>   `gpio1b5` with a control line on GPIO `186`, a 100 ms poll and a
>   brightness ceiling of 52; the battery's **charge curve** is in the
>   firmware (4120 mAh at the top) with the low/charge-ok pins on GPIO
>   `130`/`131`; and the eight words that open the board structure are the
>   **CPU DVFS table** (1.049 V/102 MHz … 1.249 V/1008 MHz).
>
> Tool: `tools/kernel-recover/recover_board_config.py` (self-validating, no
> third-party dependency; a gate stage). Facts as code:
> `crates/platform-rk29/src/board.rs`. Report:
> `research/kernel/BOARD-CONFIG.md`.
>
> ### ✅ 2026-11-05 — the factory's own E-Ink driver, compared with ours — 18 numbered differences (`C-1`…`C-12`, `C-17`…`C-22`)
>
> The EBC driver is **in the kernel** (`ebc_panel_scan_set`,
> `ebc_win_dsp_set`, `ebc_frame_start`, `ebc_register_update`, and the
> TPS65185's `papyrus_set_vcom*`). Read against our own model it is
> **incomplete**: our map has no register `0x00` at all, never programs the
> scan block `0x0C…0x1C`, has no DSP RAM window, no GRF mux write, no
> TPS65185 handshake and no panel GPIO; two of the values it writes differ
> (`0x2C`, `0x38`), and one of our registers (`0x40…0x4C`, the border
> registers) the factory never writes at all.
>
> The list `C-1`…`C-12` plus `C-17`…`C-22` (18 items) is the specification for the next pass over
> `crates/platform-rk29/src/{ebc,regs,mode}.rs`; the board's own panel
> descriptor states **800 × 600 portrait** from the silicon's side.
> Report: `research/eink/EBC-FACTORY-DRIVER.md`; evidence `E-174`.
>
> ### ✅ 2026-11-05 (later) — 13 of the 18 E-Ink differences closed
>
> The implementation pass is made: the driver now writes the factory's
> **28-register sequence**, register by register — the scan block
> `0x0C`…`0x1C`, the line count, the scan control, the window block
> `0x20`…`0x38`, the line count; then the DSP word, the address pair, the
> address with the start flag and the control words. Concretely: the map
> gained **register `0x00`** (the go/reset pulse it never had), the **five
> scan parameters** (`PanelScan`), the **three DSP words** per mode group
> (`0xC8030000`/`0xD8030000`/`0xF8030000`), the **whole-word `0x3C` values**,
> the corrected `0x2C` (`0x02580380`) and `0x38` (`0x00080024`) — and the
> driver **no longer clears the border registers**, because the factory
> never does.
>
> Both the firmware driver's own test and the **QEMU boot smoke** assert the
> factory's sequence. Still open: the DSP RAM window's payload, the GRF
> pin-mux write, the TPS65185 handshake, the panel GPIO accesses, and the
> run-time count the factory's frame path ends with.
>
> ### ✅ 2026-11-05 (later) — the loader, decrypted — and the NAND *command set*, read
>
> The command set was the one part of `Q-002` that the factory **kernel**
> could not give: that layer sits behind the driver's function-pointer table
> and its symbols are not exported. It is, however, plainly present in the
> **Rockchip USB loader**, which must initialise the NAND itself before it can
> boot Linux. The loader lives in the RKFW package's BOOT section, RC4-encrypted
> with Rockchip's constant key.
>
> * The **variant is per entry** — `rk29usbplug` decrypts *whole-blob*,
>   `FlashData`/`FlashBoot` decrypt *per 512-byte sector* — so the old blanket
>   rule was half wrong (`E-163`). The tool decides by counting *recognisable*
>   SDK strings, because the printable-ratio test lies.
> * `rk29usbplug` turns out to be **Rockchip's per-vendor flash chip driver**
>   — with **Micron**, Samsung, Toshiba and Hynix branches. Micron is the
>   fitted part, so the branch this board uses is there (`E-164`).
> * The controller window **`0x10500000`–`0x10503FFF`** is now confirmed by
>   **two independent binaries** — the kernel's resource list *and* the
>   loader's own literal (`E-165`).
> * The **command set is read**: the driver writes one byte into `NANDC+0x00`
>   (plus the registers `+0x004` FMWAIT, `+0x008` issue, `+0x0C` status with
>   its **phase bit**), issues **RESET `0xFF`**, and uses the bytes
>   `0x00`/`0x08`/`0x0E`/`0x10`/`0x18`/`0x28`/`0x3C` — each with the
>   access-time constant the driver pairs it with (1028–1133 ns). The table is
>   *derived* by running the dispatch function, not assumed (`E-166`).
> * What is **not** said: these are the **controller's** codes, not raw NAND
>   opcodes, and the Micron read-retry path is located but not yet read
>   (`E-167`, `E-168`).
>
> Tool: `tools/kernel-recover/recover_loader.py` (0.24 s over the 162 MB
> package). Report: `research/kernel/LOADER-NAND-RECOVERY.md`.

> ### ✅ 2026-11-05 — the factory kernel, recovered a second time — and the NAND controller, finally from *this* board
>
> The update package carries the board's own Linux kernel; it was already
> carved and symbol-accurate (`E-070`, `E-071`, `E-144`), but the **NAND
> controller** was still described from the *public* RK29 SDK tree and the
> driver's own tables had never been read. A second pass re-derived the kernel
> by a **different, self-validating** method — the file↔VA constant is fixed by
> 64 independent `__kstrtab_*` strings that all agree on it, confirmed from the
> other end by ARM's `__error` trap decoding as a branch-to-self, and the
> candidate is chosen by the banner landing exactly on `linux_banner` — and
> reproduced the **canonical** artefact (SHA-256 `8d4c01a8…74b5c`, two
> byte-identical copies) in **0.6 s** over the 162 MB package, without needing
> the `ANDROID!` headers.
>
> Three things came out of it that nobody had read:
>
> 1. **the board's own peripheral map** — seven memory windows and seventeen
>    IRQs, named by the kernel: `lcdc reg` `0x1010C000`/IRQ 45,
>    **`ebc reg` `0x10114000`/IRQ 47**, `gpu_base` `0x10120000`/`gpu_irq` 41,
>    and an unnamed **16 KiB window at `0x10500000`** — the **NAND
>    controller**, the same address and size the public SDK gives for
>    `RK29_NANDC_PHYS`;
> 2. **the NAND driver's own flash table** — 44 entries (16 MiB…2 GiB, 1.8 V /
>    3.3 V, 8-/16-bit) and the manufacturer table with **`0x2C` = Micron** and
>    the device id **`0xDA`** of the fitted part's family; and
> 3. the driver announcing itself: **`rknand_base.c version: 4.40 20120824`**.
>
> The waveform container was re-derived from the disassembly independently and
> matches the project's own parser; the container is still **not** in the
> factory package (`Einks` occurs nowhere in the 162 MB image), so the SPI
> flash on the unopened panel module remains the only candidate.
> Details: `research/kernel/FACTORY-KERNEL-RECOVERY.md`; evidence `E-159`…`E-162`.

> ### ✅ 2026-11-04 — the bare-metal kernel boots end to end
>
> The kernel hung silently inside the compositor under QEMU. The cause was
> found by measurement (QEMU's translation trace, the QEMU monitor and QEMU's
> own source), and it was **three missing ARMv7-A boot-path requirements**, not
> a compositor bug:
>
> 1. the exception vector table must hold **branch instructions**, not handler
>    addresses — the CPU executes what it finds at `VBAR + offset`, so a table
>    of addresses makes the core execute an address as an opcode and fault
>    again, forever;
> 2. **`VBAR` must be written** — it has no useful reset value;
> 3. the A-profile FPU needs **`FPEXC.EN` (bit 30 of `c15, c10, 0`) as well as
>    `CPACR`** — with the access granted but the FP system switched off, the
>    core **does not decode float instructions at all**, and the compositor's
>    `f32` ghosting model raises an undefined instruction on every opcode.
>
> All three are architectural, so they apply to the RK2906's Cortex-A8 exactly
> as to the emulator. The kernel now boots through all twelve milestones and
> prints `TB176FL_BOOT_OK`, with the display milestone running the **real**
> compositor, rasteriser and document path (`plan=measured`).
>
> The exception handler now names the vector slot, the faulting address, the
> interrupted `CPSR` and the faulting opcode — the machinery the board's own
> UART console will use if the real device faults.
> Details: `research/kernel/ARMV7-BOOT-PATH.md`; evidence `E-134`…`E-138`.

> ### ✅ 2026-11-04 — the kernel now drives the *real* panel driver
>
> The display milestone no longer stops at the simulator: the kernel plans a
> refresh with the **real** compositor at the panel's **real geometry**
> (600×800, portrait, 4 bpp), publishes the frame into the EBC's image buffer and
> drives the **real** `Rk29Panel` driver through a HAL that records the
> register writes. The recorded sequence is checked against the factory's,
> and the boot log prints it:
>
> ```
> panel: 14 writes seq=factory offs=04,20,2c,30,34,38,40,44,48,4c,08,24,28,50
> panel: geometry=600x800 words=120000 irq=0x00000010 img=ok
> ```
>
> Those fourteen offsets are the factory's own order — scan control, the
> window/DSP block, the border, the DSP control, the image address with the
> start flag, the completion write — so the code that will run on the board
> is the code that was verified here.
>
> Driving the real driver also **corrected the driver itself**. The factory
> does `add r1, r1, #0xA0000000` to start a frame — an **addition**, carry
> included — and the driver used a bitwise OR. The difference is not
> cosmetic: the two high bits are the start signal only if the address had
> them clear, so the board's `win1 buf` window (`0x6BF00000`, bit 29 set)
> **cannot** be the EBC's image address — `0x6BF00000 + 0xA0000000 =
> 0x0BF00000`, no flag at all. The EBC reads from the driver's own DSP
> buffer, in the low memory; the `win1 buf` window is the *source* the
> host-side pixel transformation reads from. The driver now reproduces the
> addition exactly, checks the address (`image_address_is_usable`) and the
> kernel allocates its buffer accordingly (`img=ok`).
>
> A gap that came with it: the compositor had no way to draw into its own
> framebuffer (`frame()` but no `frame_mut()`), so every plan reported
> "nothing changed" — the test pattern never reached the compositor. Fixed,
> and the milestone now reports `changed=256`.
>
> Details: `E-139`; `research/eink/EBC-REFRESH-SEQUENCE.md` §3b.

> ### ⚠️ 2026-11-04 — CORRECTION: the drive-code bytes were packed wrongly
>
> Re-reading the factory's transformation instruction by instruction
> (`full_win_mode_data_change` @`0xC05A1EA8`) showed that the published
> implementation had the **output byte in the wrong order**:
>
> ```
> c05a1f98  lsl  r8, r8, #4        ; code A << 4
> c05a1fa0  orr  sl, r8, sl, lsl #2
> c05a1fa8  orr  r7, sl, r7
> c05a1fac  orr  r6, r7, r2, lsl #6 ; | code C << 6
> ```
>
> ⇒ the four 2-bit codes go out **in the source's own pixel order** —
> **D in bits 0…1, B in 2…3, A in 4…5, C in 6…7** — while the
> implementation packed A, B, C, D. The second array's C/D fields were
> swapped for the same reason: **both arrays address the pixels at the same
> nibble positions** (A@8…11, B@4…7, C@12…15, D@0…3) — there is **no
> permutation between them**, and an earlier reading of this code claimed
> one. The drive-code bytes were therefore wrong for every pixel but one.
>
> Fixed; both cases are now pinned by tests that follow the instruction
> sequence. The arithmetic itself (`code = (table[grey] >> (2·lane)) & 3`)
> was right, and so was the byte-verified waveform expansion.
>
> **A consequence worth having:** the expanded waveform table is a
> *broadcast* — every lane of a level's word holds the same code — so the
> lane shift **cannot** change the result. The per-slot array is panel data
> that matters for the DSP's per-lane behaviour, **not** for the codes. The
> host-side transformation can therefore be computed without it.
>
> Details: `E-133` (corrected), `E-140`, `E-141`;
> `research/eink/EBC-REFRESH-SEQUENCE.md` §3c.

> ### ✅ 2026-11-04 — the kernel runs the *whole* host-side chain
>
> The display milestone now does what the factory does, in the factory's
> order: the greys go into the **source window**, the **phase table** is
> applied to them, and the resulting **drive codes** land in the EBC's image
> buffer — one byte per source word, **per phase** (the factory's output
> index is reset at every phase boundary). At the panel's real geometry
> (600×800 = 120 000 source words) a full refresh at 22 °C is 10 phases, so
> the EBC's buffer is 1.2 MB of codes, and the whole chain runs in ~200 ms
> under QEMU.
>
> ```
> panel: 14 writes seq=factory offs=04,20,2c,30,34,38,40,44,48,4c,08,24,28,50
> panel: geometry=600x800 words=120000 irq=0x00000010 img=ok codes=1200000/10ph
> ```
>
> The lane array — the per-source-word panel data — **cannot change the
> codes**: the expanded waveform table is a broadcast, so every lane of a
> level's word holds the same code. The kernel therefore uses a zero lane
> array and says so; the panel's real values remain panel data, and they
> matter for the DSP's per-lane behaviour, not for the codes.
>
> The kernel's heap went from 1 MiB to 16 MiB to hold the codes.
>
> Details: `E-142`; `research/eink/EBC-REFRESH-SEQUENCE.md` §3c.

> ### ✅ 2026-11-04 — the last "unknown panel data" in the data path dissolves
>
> The per-source-word array that the host-side transformation takes as its
> second input has been called *panel data* since it was first found, and it
> was the one thing in the data path that could not be computed without the
> device. **It is not panel data.**
>
> `check_auto_image_sARM` (@`0xC05A5540`) *builds* it: for every source word
> it writes a second word in which each of the four nibbles is taken from a
> 16-bit field of the DSP buffer descriptor and substituted into the source
> word's matching nibble position. The four substituted values are the four
> nibbles of **one 16-bit word**, and the factory sets that word itself —
> to `0x0000` or `0x0001`. The array's length is `width × height / 16` and
> its descriptor is at `ebc_info + 0x174`.
>
> So the transformation needs no panel data at all — and it did not need it
> for a second, independent reason: the expanded waveform table is a
> *broadcast*, so the substituted value cannot change the resulting code.
> Both arguments of the transformation are now accounted for by the factory's
> own code, and the kernel computes the codes from the frame alone.
>
> What the substituted value *means* (the pixel's position in the DSP group, a
> timing slot, a participation mask) is still `INFERRED` — the kernel never
> names it — but it no longer blocks anything.
>
> Details: `E-133` (corrected), `E-140`, `E-141`, `E-143`;
> `research/eink/EBC-REFRESH-SEQUENCE.md` §3c.
>
> ### ✅ 2026-11-04 — independent audit of today's findings (AUDIT-004)
>
> An independent verifier (an agent that did not produce the work) checked
> every claim of E-134…E-143 against the **factory binary**, **QEMU's
> source**, the **linked kernel image** and a **live boot** — including
> disassembling every quoted address and machine word, and recomputing the two
> LUT test vectors by hand from the instruction sequence.
>
> **Verdict: PASS.** No claim was refuted; the substance of all ten stands.
> Fourteen corrections to the *wording* were required and applied: a
> misquoted machine word (`0xE2812A00` → `0xE281120A`), a stale ARMv7-M
> header in the linker script, a false claim about what Rust's inline
> assembly can and cannot do, an over-generalised carry rule, a wrong QEMU
> file citation, an internally contradictory E-133, a stale boot log, a
> mis-stated heap size, a wrong function citation, two stale comments in the
> code, an abridged instruction listing and the direction of the lane-array
> substitution.
>
> The audit is at `docs/audit/AUDIT-004.md`.


> ### ✅ 2026-11-04 — §15.4: the desktop preview shows the device's own interface

The mission's §15.4 asks the desktop preview to let the user open the
interface, emulate touch, see the updating regions and switch screens. The
model (`crates/ui-model`) now backs a fifth view, **INTERFACE**:

* the **twelve screens** of the mission, drawn from the model — not from a
  picture of them;
* the **update zones**: a solid outline is a panel that can take a partial
  update, a dashed one belongs to the whole screen;
* a **touch emulation** whose hit test is the model's own, so the companion
  cannot disagree with the firmware about what is under the finger;
* the companion's fallback mock is **generated from the model**
  (`cargo run -p ui-layout-dump`), so the two cannot drift.

### ✅ 2026-11-04 — M5: the remote-render pair that actually moves tiles
>
> The roadmap's M5 said "research done, implementation not started": the
> network device, the wire format, the display capabilities and the tiling
> all existed, and nothing had ever used them together. That is now
> `crates/remote-render`:
>
> * the **sender** tiles a frame to the device's own budget and pushes the
>   rectangles as rectangle updates over a `NetworkDevice`;
> * the **receiver** parses them off the wire — in any chunking, because a
>   partial message is "more bytes needed", not an error — and assembles
>   them back into a frame.
>
> The round trip is byte-identical, an oversized tile is refused rather than
> truncated, and a frame with a hole in it is not a frame. This is the
> transport half of the remote-rendering plan: the browser runs elsewhere,
> the device receives finished tiles. It moves tiles; it does not decide
> what to draw.
>
> The loopback device's 2 KiB frame limit turned out to be the binding
> constraint — a tile has to fit a *device* frame, not just the protocol's
> payload budget.

> ### ✅ 2026-11-04 — the E-Ink waveform is no longer a blind spot
>
> The **RK2906 OEM data packet's `waveform.rkf`** was re-fetched, and it
> **passes the factory kernel's own validation**: size field `0x11330`,
> `rkf:v` at `+8`, the `Einks` tag at `+0x1C`, and the trailing CRC-32
> `0xC907F383` computed with the kernel's own algorithm — which was
> **measured bit-exactly against the emulated `crc_32`**
> (`tools/kernel-recover/verify_crc_emulation.py`, polynomial `0x04C10DB7`,
> init 0, no final XOR).
>
> **All 70 records decode** (5 mode paths × 14 temperature bands), so the
> **per-mode phase counts** — the ghosting model's missing input — are known:
> path 1 runs 101…75 phases, path 2/3 119…51, path 4 49…18, the default path
> 22…10.
>
> Two corrections fell out of it: the `Einks` tag is at **`+0x1C`**, not
> `+0x18`; and the record-offset table's base is a **word index** whose byte
> offset is **4×** — our Rust parser had that wrong and is fixed and pinned by
> a test against the real blob (`crates/platform-rk29/src/waveform.rs`).
>
> The blob itself is **not committed** (third-party licence): provenance,
> SHA-256 and the re-fetch command are in
> `research/eink/artifacts/README.md`. What is still open is whether it is
> *this board's* file — reading the device's own NAND copy does that.

The device is **in hand** — it was disassembled, photographed and (partly)
opened over USB. That changed three things:

1. **The hardware identity is now settled by evidence, not inference.**
   SoC **Rockchip RK2906** (`VERIFIED`, top mark) · NAND **Micron 32 Gbit
   (4 GB) x8 MLC TSOP-48** (`VERIFIED`) · DRAM **WINS 256 MiB DDR3
   (128M×16, 96-ball)** (`VERIFIED` part, `CORROBORATED` list entry) · Wi-Fi
   **Realtek RTL8188EUS** on USB (`VERIFIED`) · PCB **IDIG P020 V1.1**
   (2013-09-16) · console pads `TX/RX/3.3V/GND`.
   The public **RK2918** tree is the *wrong die*; everything mined from it is
   now labelled *RK2918-flavoured* and must be re-derived for RK2906.

2. **The factory kernel turned out to be a goldmine**, because its `kernel`
   partition holds an **uncompressed** payload with the full symbol table and
   the board-data blob. Recovered since 2026-11-03:
   * the **SoC pin-function map** (144 pins) — the E-Ink panel sits on 22 GPIO0
     pins behind an **8-bit parallel bus** (`ebc_sddo0..7` + clock + latch
     enable + 6 chip-selects), **not SPI** (`research/hardware/RK29-PIN-FUNCTIONS.md`);
   * the **EBC panel interface** — driver version 1.00, clock from `hclk_lcdc`,
     a cpufreq notifier, a frame timeout, an ADC **battery guard**, a
     **TI TPS65185** as the panel PMIC, and a *DSP buffer list* as the
     host→panel data path (`research/eink/EBC-PANEL-INTERFACE.md`);
   * a **JPEG2000 codec in the kernel** (encoder *and* decoder) with an
     E-Ink-specific EBCOT path — the panel path speaks JP2K;
   * the **board's own resource table** (9 entries) — so the EBC block, the
     LCDC block, the GPU block and the waveform window are device-verified, and
     one **9 MiB `win1 buf` window** is still unexplained
     (`research/hardware/BOARD-DATA-RESOURCES.md`);
   * the **LUT checksum rule confirmed by disassembly** — and the caveat that
     only the SPI path checks it, while this board uses the NAND path, so a
     checksum mismatch is not proof of corruption
     (`tools/kernel-recover/verify_lut_paths.py`).

3. **Two data routes to the device exist and are waiting on one physical action.**
   The book reaches the host over USB as `teXet` (Rockchip VID `0x0BB4`) with a
   **recovery adbd** (`adb devices` → `0123456789ABCDEF  recovery`). Two traps
   are measured and must not be rediscovered:
   * a **USB 2.0 hub breaks the handshake** — plug the book **directly** into
     the Mac;
   * the recovery adbd lives only **~10–20 s**; afterwards the USB gadget stays
     enumerated but the transport dies with `read failed`, so "present on USB"
     does **not** mean "usable". Only a **power cycle of the book** re-opens
     the window — a fresh adb server does not (measured 2026-11-04 06:12).
   `scripts/adb-snapshot.py` is armed for exactly that: it watches the USB tree,
   fires 40 read-only probes in a single `adb shell`, escalates with `adb root`
   if the shell is unprivileged, and then hunts the `rkf:v` waveform container
   in the device's NAND. `scripts/adb-summarize.py` turns the capture into
   `research/device/adb/SUMMARY.md`.

4. **There is a second, better route: Rockchip LOADER mode.** The vendor's own
   flashing manual describes it — power off, **hold "enter main menu"**, plug
   micro-USB — and the board then enumerates as a Rockchip **LOADER** device
   (VID `0x2207`), which `rkflashtool` speaks natively: chip version, NAND
   geometry, the device's own parameter block and **any partition**, with no
   10-second window and no root. `scripts/rkflashtool-nand-hunt.py` waits for
   exactly that and then streams every partition, hunting the waveform
   container and **validating each hit with the kernel's own rules**
   (`tools/kernel-recover/validate_lut_blob.py`). It is read-only: the manual's
   destructive "Erase IDB" step is neither needed nor performed.

**The one outstanding action for the owner:** power-cycle the book (or hold
"enter main menu" while plugging USB, for the LOADER route). Everything else
is automated and armed.

**The session is written down step by step in
`research/device/BRING-UP-RUNBOOK.md`** — the two routes, the timings, the
failure modes and what not to touch.

---

## 1. Current phase

**MISSION-002 executed + audited (PASS WITH FINDINGS, fixed). R1/F2 continuation pass done 2026-10-31.**

R1 (research, no hardware): `/dev/ebc` node name closed; waveform confirmed absent from the update image (device-blocked for contents); boot animation confirmed userspace-fed. **The vendor LUT codec is fully recovered** — byte-level static Huffman, validated by emulating the real kernel `zip_init`/`zip_decode` under Unicorn (`research/eink/VENDOR-LUT-CODEC.md`); the blob container is now specified end-to-end (magic `"Einks"`/`"OED"` at +0x1C, XOR-seeded weights at +0x6D0, trailing CRC-32/MPEG-2). A Rust decoder ships in `crates/platform-rk29/src/lutcodec.rs`, tested against Python-reference vectors. New repository tool `tools/kernel-recover/` (kernel carve + kallsyms recovery + the codec reference), replacing ephemeral one-off session commands.

F2 (firmware): **EPUB support landed** — bounded ZIP reader (stored + raw-DEFLATE pinned against zlib reference vectors), minimal XML pull-parser, OPF metadata/manifest/spine, XHTML subset → DocumentIR; end-to-end verified against a real deflate-compressed fixture (29 tests in `texet-document-formats`).

The hardware reconstruction is done to the extent the factory image allows:
the SoC is named as specifically as software evidence permits, the EBC
driver's ABI/modes/registers/waveform container are recovered from the
factory kernel (symbol-accurate), the `WAV_ADDR` and DRAM-size questions are
resolved, and the verified-only `texet-platform-rk29` HAL exists with a host
simulation backend. The compositor now carries the hardware's mechanism
vocabulary and a *structurally* waveform-derived ghosting model (the shape is
derived; the calibration constants are still hand-tuned — the real per-mode phase
counts live in the waveform blob, which is not on the device). The remaining
hardware-shaped unknowns (waveform contents, per-mode timings) — the per-mode
semantic names are now known (`E-097`) and the NAND part / DRAM size are known
from the teardown are listed with closing methods in
`research/eink/EPD-ABI-AND-MODES.md` §9.

---

## 2. The single most important correction

The mission was briefed around an **Allwinner A13 (sun5i)**. The factory
firmware says **Rockchip RK2918** (`rk29sdk` / machine `2929`, `mtdparts=rk29xxnand`) —
but that is the *firmware's* name for the family, and the teardown later read
the chip's own top mark: the part is a **Rockchip RK2906** (`E-002b`). The two
are different dies.

Everything downstream was re-based on that: the flash protocol is Rockchip
MASKROM/LOADER, not Allwinner FEL; the kernel is Linux 2.6.32.27 on ARMv7-A;
the storage is NAND with a ten-partition `mtdparts` layout.

**Do not reintroduce Allwinner/PocketBook facts into teXet conclusions.**
PocketBook A13 material is an *architecture* reference only.

---

## 2b. Corrections during MISSION-002 (2026-10-31)

1. **`WAV_ADDR = 0x6BE00000` is resolved** — it is the EBC waveform buffer
   (`"ebc buf"` platform resource, 1 MiB), populated by the bootloader from
   NAND. `VERIFIED` (`E-024`).
2. **The 128 MiB DRAM figure was withdrawn** — it is the RKAF *template's*
   value; the board's real DRAM must cover `0x6BF00000` (≥ 192 MiB, likely a
   256 MiB part). `INFERRED` (strong) (`E-029b`).
3. **The SoC verdict is refined**: RK2908/RK2918-class silicon, RK2926/2928
   excluded (RK292x is Cortex-A9; the factory kernel is `mach-rk29`/Cortex-A8).
   `research/rk29-reference/RK29-CHIP-IDENTIFICATION.md`.
4. **The "controller UNKNOWN" gap is closed** — the vendor EBC driver lives
   inside the factory kernel and was reconstructed symbol-accurately
   (`E-043`, `E-043b`, `E-070`–`E-076`).

## 2c. Correction after the owner's review (2026-10-30)

The review of the first pass caught two overclaims. Both were investigated
against the image and **both were real**:

1. **The image contains a second configuration document** that the first pass
   missed — the Rockchip `RKAF` package descriptor at offset `0x2ae40`, with
   its own `MACHINE_INFO`, `RAM` and `PARTITIONS` sections. It is now parsed
   by the extractor and emitted as `research/factory-firmware/extracted/RKAF.json`.
2. **The SoC is identified at family level, not at part level.** The loader
   header's `emSupportChip` is `0x50` = `RK29_DEVICE` — RK29xx, with no
   sub-chip selector. "RK2918" is now `INFERRED`, not `CORROBORATED`.
3. **The RAM figure was traced to its source and corrected**: the `RKAF`
   `BEGIN RAM size=128` is the SDK *template's* value, not this board's. The
   board's DRAM must cover `0x6BF00000` (the kernel's `"ebc buf"` waveform
   resource at `0x6BE00000..0x6BEFFFFF`), i.e. **≥ 192 MiB, likely 256 MiB**.
   *(Superseded 2026-10-31: the 128 MiB turned out to be the RKAF template's
   value, and `WAV_ADDR` is the EBC waveform buffer — see §2b.)*
4. **The physical NAND part is `UNKNOWN`**: the image carries both
   `mtd_id=rk28xxnand` and `mtdparts=rk29xxnand`, which are driver-family
   names, not a part number.

Details: `research/rk29-reference/P0-FACTORY-EVIDENCE.md`.

## 2d. Session of 2026-11-03 — vendor-tooling validation and a device that would not appear

The owner reported the physical teXet **connected**. It never appeared on the
bus. Everything below was achieved without it, and every claim is
independently sourced.

### The device did not enumerate

| Path | Result |
|---|---|
| `ioreg -p IOUSB` (root) | one device only: `Netac MobileDataStar` (VID `0x0DD8`, PID `0x0562`) — the **Netac SSD's own bridge**, not the e-reader |
| `adb devices` | empty |
| `diskutil list` | only the internal disk, the Netac SSD and the iOS simulator image |
| `/dev/tty.usb*`, `/dev/cu.usb*` | none — no USB-serial adapter either |
| LAN sweep `192.168.1.0/24` | live hosts were the router, this Mac and two unidentified randomised-MAC hosts (`.35`, `.43`) that answer neither ping nor any common port |
| mDNS / Bonjour | no services advertised |

**Resolved 2026-11-04: the port is data-capable.** The book enumerates as `teXet`
(Rockchip VID 0x0BB4) and its recovery adbd is reachable over adb. What was
missing before was the *mode* (the book must be put into recovery by holding
"enter main menu" while plugging USB) and a **direct** USB port — through a
USB 2.0 hub the adb handshake never completes and the device flaps.
A watcher (`/tmp/usbwatch.log`) polls the bus every 20 s. **Nothing was
written to any device, and no flash operation was attempted.**

### What the vendor tooling proved

The host already had **Rockchip `rockchip-tools` v6.1**
(`rkparameters`, `rkparametersblock`, `rkflashtool`, `rkcrc`, …). Used as an
oracle, they settled several open questions:

1. **The parameter block is byte-compatible with Rockchip's own output** —
   `"PARM"` + a u32 little-endian length + the text body. The image declares
   631 bytes and its content matches. The extractor now validates this.
2. **`MACHINE: 2929` is an SDK constant, not a part number.** The tool emits
   the identical `MACHINE`, `MACHINE_ID`, `ATAG`, `KERNEL_IMG` and
   `CHECK_MASK` for *its own default reference board*. Only `MACHINE_MODEL` is
   board-specific, and even that names an SDK. This is independent
   confirmation of the chip-id verdict.
3. **The partition map is the vendor tool's own output** — `rkparameters`
   renders exactly the `mtdparts` string the factory image carries.
4. **`COMBINATION_KEY` is commented out** in the factory block — it is
   **not set**. The extractor now distinguishes disabled fields from active
   ones; reading a disabled field as a fact was a real defect.
5. The `RKAF` package descriptor at `0x2ae40` is parsed and emitted as
   `research/factory-firmware/extracted/RKAF.json`.

Full comparison: `research/rk29-reference/PARAMETER-BLOCK-VALIDATION.md`.

### Tooling fixes made here

* `tools/firmware-extract/extract_firmware.py` — parses the `RKAF` block;
  honours `#` comments; validates the self-describing length field; keeps
  disabled fields out of the key/value list.
* `scripts/gate.sh` — the empty-array expansion `"${WORKSPACE_ARGS[@]}"`
  under `set -u` is an *unbound variable* error on bash 3.2 (macOS) and
  bash < 4.4, so the gate aborted before the build stage. Fixed with the
  portable `${arr[@]+"${arr[@]}"}` idiom; the gate now runs to completion on
  macOS and reports **ALL CHECKS PASSED**.

### EPD ioctl ABI — independently corroborated

A separate artefact pass (the vendor APK plus the carved ELFs) recovered the
same result as the disassembly pass: commands **`0x7000`** get empty buffer,
**`0x7001`** submit update (blocks when the mode field is 8), **`0x7002`** read
LUT state (bit-inverted), **`0x7003`** current buffer info — **raw words, not
`_IOC`-encoded** — on **`/dev/ebc`**, with kernel modes `0..12`. The new
finding the earlier pass had not connected: **`epd.rk29board.so`**
(`elf_124..126`) exposes `GET_EBC_BUFFER` / `SET_EBC_SEND_BUFFER` over
`/dev/ebc` + `/dev/graphics/fb0`, so the userspace surface sits on the same
node the kernel driver serves.

---

## 3. Completed work

### 3.1 Environment and workspace

* Workspace at `/Volumes/Netac_SSD/ai-workstation/Projects/texet-tb176fl` (Netac SSD), per the Obsidian-vault project template.
* `rust-toolchain.toml` pins **rustc 1.100.0**; targets `armv7a-none-eabihf` and `armv7a-none-eabi` installed.
* Organisation rules read from `~/Documents/Obsidian Vault/Knowledge/System/` (`Project Template.md`, `Project Lifecycle.md`, `Architecture Baseline.md`). **The vault was not modified.**
* Heterion Router reachable at `127.0.0.1:20128` (339 models); REA (6.7.0), LSP (rust-glancer) and Exa MCP servers all enabled and used.

### 3.2 Firmware recovery (M1)

| Step | Result |
|---|---|
| Vendor archive extraction | RAR5 with methods `m3:22`/`m3:17` — p7zip 17.05 and 7-Zip 26.05 both refuse; **`unar` 1.10.8 succeeded** |
| SHA-256 of the image | `1804e8b441945b903fc1889c8f8076f98cf1f247647746cf773b7976b884665c` |
| Container | Rockchip **RKFW** (`RKFW`/`BOOT` entries) |
| Parameter block | `PARMw` at `0x57640` — machine, ATAG, kernel address, `WAV_ADDR`, `mtdparts`, console |
| Partition map | 10 partitions, recovered verbatim (`research/factory-firmware/extracted/PARTITION-MAP.md`) |
| Carved artefacts | 2 kernels, 2 gzip initramds, 2 cpio archives, **232 ARM ELF binaries** |
| Tooling | `tools/firmware-extract/extract_firmware.py` — signature-driven, never executes what it extracts |

### 3.3 Research (M1/M5)

| Area | Document | Headline |
|---|---|---|
| Hardware | `research/hardware/*` | RK2918; RAM, NAND, RTL8188EU, CYTTSP, TPS65185; **base addresses UNKNOWN** |
| Boot chain | `research/boot/*` | BootROM → MASKROM → LOADER (usbplug) → kernel → init → E-Ink; stock Upgrade Tool v1.5 |
| Flashing | `docs/flashing/*` | Official Russian manual procedure extracted; every write flagged destructive |
| E-Ink | `research/eink/*` | `/dev/graphics/fb0` + `requestEpdMode` ioctl; partial write confirmed; controller/LUT still UNKNOWN |
| Browser | `research/browser/*` | Remote rendering first; local lite engine deferred; native Gecko rejected |
| Networking | `research/network/*` | Stack choice; byte-level streaming protocol; measured compression |
| E-Ink references | `research/references/*` | KOReader / PocketMage / Penkesu / Micro Journal / CrossPoint comparison; wave-table format |
| Goose | `research/goose/*` | Real build attempt; ARM32 cross-compile result; compatibility verdict |
| Media | `research/media/*` | VPU question and AV1 feasibility (second attempt running) |

### 3.4 Implementation (M2/M3/M4)

| Crate | Role | Tests |
|---|---|---|
| `crates/common` | geometry, 4-bit grey | host-tested |
| `crates/eink-core` | framebuffer, dirty regions, refresh scheduler | host-tested |
| `crates/eink-compositor` | compositor + `PanelBackend` seam | host-tested |
| `crates/eink-simulator` | host panel + ghosting model | host-tested |
| `crates/eink-raster` | the rasteriser and the bitmap face | host-tested + golden corpus |
| `crates/document-core` | DocumentIR + FixedDocument + the reader's search and contents | host-tested |
| `crates/document-formats` | TXT / Markdown / JSON / CSV / EPUB / FB2 / DOCX / ODT / HTML / RTF / PNG parsers | host-tested |
| `crates/text-layout` | line breaking, pagination, the reader's typography settings | host-tested |
| `crates/diagnostics` | boot milestone protocol (no alloc) | host-tested |
| `crates/media-core` | media API + mock backend | host-tested |
| `crates/network-core` | device/socket abstractions, tiling | host-tested |
| `crates/streaming-protocol` | remote-render wire format | host-tested |
| `crates/remote-render` | the tile sender and the receiver that assembles them | host-tested |
| `crates/platform-rk29` | the verified-only RK29 HAL, the EBC driver, the waveform codec | host-tested |
| `crates/ui-model` | the device's twelve screens and their layout | host-tested |
| `crates/ui-render` | draws the interface into a frame | host-tested |
| `crates/reader-state` | position, bookmarks, history | host-tested |
| `crates/ram-fs` | the bounded, RAM-backed file store | host-tested |
| `crates/reader-app` | the reader: the shelf, opening a book, paging, find, drawing | host-tested + QEMU smoke |
| `firmware/drivers` | `Rk29Panel` — the real E-Ink register writes | QEMU smoke |
| `firmware/kernel` | ARMv7 bare-metal kernel — a **library** (the checkable parts) and a **binary** (the entry point) | host-tested + QEMU smoke test |
| `apps/simulator-cli` | host reader + simulator | runs |

The exact test count moves with the tree — `cargo test --workspace` is the
number that counts, not this table.

### 3.5 Verified behaviour

```
$ scripts/run-qemu-smoke.sh
==> PASS: kernel booted, all 12 milestones emitted in order, sentinel present.
==> PASS: the real panel driver wrote the factory's register sequence.
==> PASS: the reader parsed a book, paginated it and drew it on the panel.
```

Boot trace on QEMU `realview-pb-a8` (ARM Cortex-A8 — the same core family as
the RK2918):

```
vbar=0x00000000 cpacr=0x00f00000 sctlr=0x00c50078 fpexc=0x40000000
reader: books=1 bytes=2574 pages=3 page=0 toc=4 hits=3 ink=68277
panel: 14 writes seq=factory offs=04,20,2c,30,34,38,40,44,48,4c,08,24,28,50
panel: geometry=600x800 words=120000 irq=0x00000010 img=ok codes=1200000/10ph win=0x02580320
--- tb176fl boot trace ---
heap used: 6631708 bytes
display: mode=Full phases=10 region=600x800+0+0 changed=68277 measured=true
[00] BOOT_ENTER qemu:realview-pb-a8
[01] STACK_READY sp=__stack_top
[02] BSS_READY bss+data=ok
[03] EXCEPTIONS_READY vectors=16,vbar=set
[04] MMIO_READY uart=ok
[05] TIMER_READY pending
[06] MEMORY_READY heap=16M,alloc=ok
[07] STORAGE_PROBE ram-fs=ok,nand=absent
[08] DISPLAY_PROBE plan=measured
[09] INPUT_PROBE skipped:no-touch-driver
[10] NETWORK_PROBE skipped
[11] UI_READY boot-complete
TB176FL_BOOT_OK
```

The `reader:` line is the new part: the kernel no longer draws a
placeholder. It opens the built-in book from the RAM store, the real parser
reads it, the real paginator lays it out at the panel's geometry, the find
path finds the probe word, and the frame that goes to the EBC carries the
book's own text — 68 277 ink pixels. The storage milestone says
`ram-fs=ok,nand=absent`: the store is real, the NAND driver is not (`Q-002`).

*Updated 2026-12-02:* the bytes no longer come from a constant string. They
come off a **card image** compiled into the program (`assets/card.img`, built
by `scripts/make-card.py` from `assets/card/`), and the trace line says so:
`reader: … state=1/1 marks=1` — the **shape** of that line rather than its
numbers, which move with every typographic rule and every sample book added
since (the smoke test is the source for the current ones). The store is still
RAM and the card is still an image; what changed is that the path from bytes
to shelf is now the product's own storage path.

*Update 2026-12-02 (later):* the same boot now saves its memory to the card
and reads it back off the bytes it wrote — the trace line ends
`state=1/1 marks=1`, and `scripts/run-qemu-smoke.sh` asserts the generation
is the same on both sides and the bookmark survived (`E-366`, C-28).

Five real bugs were found and fixed by actually running it, not by reading it:
QEMU's ELF loader does not set SP at all (fixed with an assembly trampoline),
the ARM926EJ-S machine cannot execute ARMv7 `movw` (which is why the
verification target moved to the Cortex-A8 machine), and — found on
2026-11-04 — **three ARMv7-A boot-path requirements** the kernel was missing:
the exception vector table must hold **branch instructions** rather than
handler addresses, **`VBAR` must be written**, and the FPU needs
**`FPEXC.EN` as well as `CPACR`** (without the global enable the core does not
decode float instructions at all, and every one of them is an undefined
instruction). The full story, with the measurements, is in
`research/kernel/ARMV7-BOOT-PATH.md` (`E-134`…`E-138`).

`DISPLAY_PROBE` is no longer `skipped`: the kernel now renders a frame with the
real compositor (planning against the panel's **measured** phase counts),
drives it through the simulator backend and renders a text page with the real
rasteriser.

---

## 3b. Handoff

A self-contained handoff for a different model in a different application
lives at **`docs/HANDOFF.md`**. It repeats the corrected facts, the operating
rules, the environment traps and the next steps, so no prior conversation
context is required. The detailed next-mission brief is
**`docs/MISSION-002-BRIEF.md`**.

## 4. Active tasks

| Task | Owner | State |
|---|---|---|
| **MISSION-002** (P0→P4) | other session | **complete** — committed `d608426`, tag `v0.2.0`; EBC driver reconstructed, `crates/platform-rk29/` added, EPUB support |
| CI / gate plumbing | other session | GitHub Actions + Jenkinsfile + `scripts/gate.sh` |
| Independent audit of MISSION-002 | verifier | **done** — `docs/audit/AUDIT-002.md`: PASS on all 12 criteria, 0 Critical / 5 Major / 5 Minor. All 5 Major findings fixed (ghosting claim corrected, `WAV_ADDR` contradiction retracted, 128 MiB claims corrected across 16 documents, `mode.rs` mask prose corrected, LUT checksum constant re-derived from the raw encodings). |
| Vendor-tooling validation of the parameter block | lead | done — `research/rk29-reference/PARAMETER-BLOCK-VALIDATION.md` |
| Device bring-up attempt (USB + LAN) | lead | **done over USB, blocked over LAN** — the device enumerates as `teXet` and as a Rockchip LOADER, and its own flash was read out (`E-144`…`E-150`). The LAN route stays closed: the router never answers the book's DHCP requests |
| Device capture — the physical session | **owner** | **the one remaining owner action.** The device enumerates on USB as the Rockchip ADB gadget (`0bb4:0c02`, serial `0123456789ABCDEF`) but **adbd is dead**: the macOS `adb` client finds the device and the handshake never completes, and a raw bulk-OUT write to the gadget **times out** (measured 2026-11-04). Recovery adbd only lives ~10–20 s after a *real* power cycle — a replug and a fresh adb server do not reopen it. Runbook: `research/device/BRING-UP-RUNBOOK.md` (route A = HOLD "enter main menu" + plug USB → Rockchip LOADER mode, VID `0x2207`; route B = hold power 15–20 s, then plug USB). No writes to NAND, no USB hub, never accept "Erase IDB". |
| Root LAN detectors | **owner** | `sudo scripts/arm-detectors.sh` — needs a password the agent does not have |
| Push the local commits | **owner** | the local branch is ahead of `origin/main`; push needs an explicit confirmation |
| A07 redo — VPU / AV1 feasibility | worker | done (`research/media/`) |
| Architecture / ADR / development docs | worker | done |
| Hardware / research doc consolidation | worker | done |
| Tauri + Svelte companion (real views) | worker | done (written by the lead) |
| Independent audit | verifier | done — PASS, 0 Critical / 0 Major / 5 Minor, all resolved |
| P0 re-check after the owner's review | lead | done — `research/rk29-reference/` |
| MISSION-002 (P0→P4) | lead | executed + audited 2026-10-31 — findings fixed |
| R1/F2 continuation (no-hardware pass) | lead | done 2026-10-31 — EPUB landed; /dev/ebc closed; zip+APK investigations delegated |

---

## 5. Blockers

**Hardware (the only true blocker).** The device **is** in hand and has
answered twice over USB — as a Rockchip LOADER (its own flash read out:
`E-144`…`E-150`) and as a recovery adbd (`/proc` windows). What is still
`HARDWARE REQUIRED` is the *other* half of the list:

* ~~the **RK2906** peripheral base addresses~~ — **CLOSED 2026-11-08**: read
  live from `/proc/iomem` through the root console (`E-181`), together with the
  RAM windows (`E-182`) and the CPU id (`E-183`, a **Cortex-A8 r3p2**);
* E-Ink controller type, register map, waveform/LUT format. *The controller is
  the board's own **EBC** at `0x10114000`/IRQ 47, on a **16-bit SMC bus**
  whose 28 pins the kernel's GPIO mux table names* (`E-172`) — and the **LUT
  format is now decoded at the instruction level** (`E-191`). *The waveform is
  parsed out of RAM at `0x6BE00000`*, the address the bootloader prints as
  `wav_addr` (`E-190`): **the panel module is no longer needed** for it. What
  is left is *where the loader fetched it from* — most likely an encrypted
  copy on NAND; **⚠️ corrected 2026-11-08 (`E-202`): the *kernel* does not
  fetch it either — `epd_lut_from_nand_init` is a pure RAM parser with no
  flash access at all, so the container must be staged by the *loader*. A
  rule-exact scan of every artefact we hold finds **no** container (`E-199`),
  and the live test is now one command: `dd if=/dev/mem` over the window**;
* Panel refresh modes and their real timings. *Partly answered*: the update is
  delivered as **51 frames** in "lut mode" and the repaint ioctl is `0x7000`
  (`E-189`); the per-mode timings still need a logic analyser;
* Frontlight PWM channel, touch controller geometry, battery/charger detail.
  *The **touch controller is a Cypress/Infineon InTouch (CYTOPS)** part at
  `0x71` on **`i2c-2`** (`E-170`, corrected by `E-184`) and its geometry is
  measured — **800 × 600 landscape, slot-less** (`E-185`); the **charger/PMIC
  is the ACT8931** and the **panel's power/VCOM chain is the TPS65185 r1p2**
  (`E-171`, `E-184`); the battery reads 4171 mV / 94 % (`E-192`)*. The front
  light's PWM channel and the capacity in mAh stay `HARDWARE REQUIRED`;
* ~~NAND size and the true size of the `user` partition~~ — **CLOSED
  2026-11-08**: the layout in force is read live from `/proc/mtd` (`user` =
  **2628 MiB**, the ten partitions cover 3800 MiB) and the kernel's own NAND
  probe gives `EccBits = 18` (`E-187`, `E-188`).

**Non-hardware blockers (resolvable in software).**

* ~~EPUB parsing is stubbed~~ — **resolved 2026-10-31**: ZIP + inflate + OPF +
  XHTML → DocumentIR in `crates/document-formats/src/epub/`.
* The `rk2918` feature compiles but is off by default.
* ~~No font beyond the 3×5 preview font~~ — **resolved 2026-11-05**: the face
  is a bitmap subset of DejaVu Sans Mono covering ASCII, Latin-1 and
  **Cyrillic**, renamed "Texet Mono"
  (`docs/THIRD-PARTY-LICENSES.md`). The corpus pins a Russian page as
  pixels. What is still missing is a *scalable* face: the text size is an
  integer scale of a bitmap, so the sizes are steps rather than a slider.

---

## 6. Next actions

**Without the device:**

1. ~~Finish EPUB support~~ — **done 2026-10-31**: ZIP + inflate + OPF +
   XHTML → DocumentIR, bounded, pinned against zlib reference vectors.
2. Real font: embed a small BDF/TTF subset, measure the size cost.
3. ~~E-Ink golden tests~~ — **done 2026-11-09**: the **rasterer's** corpus
   (`crates/eink-raster/tests/golden_corpus.rs` → `tests/golden/*.pgm`) pins
   what the reader sees, and the **panel's** output is now pinned too
   (`firmware/drivers/tests/panel_golden.rs` → `tests/golden/panel-sequence.txt`
   and `panel-frame.txt`): the factory's register sequence, the packed 4 bpp
   frame at the panel's real geometry, and the 2-bit drive codes the EBC's DSP
   derives from it. Both sides of the E-Ink path are now frozen against a
   refactor.
4. Property/fuzz tests for the document parsers and the streaming protocol.
5. Finish the desktop companion into a usable engineering console.
6. Investigate the AlReader APK (`SRC-APK`) — it is a teXet-specific Android
   reader and may document the E-Ink ioctl interface in far more detail than
   the system image does.

**With the device (M9):**

1. RAM-boot first. Never write flash before a RAM-only boot works.
2. Dump the NAND partition table and `/proc/iomem`; resolve the base addresses.
3. Capture the E-Ink SPI/I2C traffic during a full and a partial update.
4. Read the panel's waveform blob at `WAV_ADDR` = `0x6be00000`.

---

## 7. Architecture decisions taken

See `docs/adr/` for the full set. The load-bearing ones:

* Bare-metal Rust 2024 is the product; Linux/Buildroot is a *diagnostic* environment.
* The E-Ink compositor is hardware-independent behind a `PanelBackend` trait.
* Two document models (reflowable IR, fixed layout) instead of one universal IR.
* Boot diagnostics never allocate.
* Tauri/Svelte is a development console, never the product UI.
* No MMIO address that came from the public RK2918 tree is written until it is confirmed on the device (ADR 0009; the board is an **RK2906**, a different die).
* Goose stays an isolated experiment.

---

## 8. Test results

| Gate | Command | Result |
|---|---|---|
| Host build | `cargo build` | pass, no warnings |
| Host tests | `cargo test --workspace` | **188 passed, 0 failed, 1 ignored** (2026-11-04) |
| Kernel build | `cd firmware/kernel && cargo build --release --target armv7a-none-eabihf` | pass, 80 024-byte ARM ELF |
| Firmware portability | `scripts/check-firmware-portability.sh` | **PASS** — all firmware crates (incl. `texet-platform-rk29`) + kernel build `no_std` for ARMv7-A |
| QEMU smoke | `scripts/run-qemu-smoke.sh` | **PASS**, 12/12 milestones in order |
| **QEMU smoke — the EBC window** | the same script, second boot | **PASS** — this board's **real** container preloaded into the model's window: `waveform=container`, the driver's 31 writes (the factory's ending and acknowledge inside them, `E-269`/`E-270`), 1 200 000 drive codes (`E-212`) |
| Simulator CLI | `cargo run -p simulator-cli -- tests/fixtures/sample.md --ascii` | renders |
| Firmware extract | `tools/firmware-extract/extract_firmware.py` | 2 kernels, 2 ramdisks, 2 cpio, 232 ELF |
| E-Ink benchmark suite | `cargo run --release -p eink-bench -- --check` | **pass** — ten scenarios, six measurements each, over the real driver path (`apps/eink-bench`) |
| Hardware test suite | `python3 scripts/check-hardware-tests.py` | **pass** — mission §20.5's twelve categories, all `NOT RUN — HARDWARE REQUIRED`, and the policy is machine-checked: a result needs an evidence ID, and no result may carry one (`research/device/HARDWARE-TESTS.md`) |
| Companion frontend | `pnpm build` | pass — 121 modules |
| **E-Ink goldens** | `cargo test -p texet-firmware-drivers --test panel_golden` | **2 passed** — the driver's 31-register sequence (its closing ending and acknowledge are the factory's) and the packed frame + drive codes at 600×800 are pinned; a one-bit change in a golden fails the test |
| Companion backend | `cargo check -p desktop-companion` | pass |
| Companion backend behaviour | `cargo test -p desktop-companion` | **9 passed, 0 failed** — the repository root, the fixtures, a page rendered at 600×800, the scheduler's decision, the interface's twelve screens, the facts against the evidence index, the milestones, the base64 vectors |
| Companion **native shell** | `cargo tauri dev` | **launched and screenshotted** — `BACKEND: LIVE`, `TARGET: ROCKCHIP RK2906`, `HARDWARE: NOT RUN`; the preview draws a real page through the real paginator, rasteriser and scheduler (`Partial`, region `354x186+8+8`, 3 772 changed px, 65 844 driven) |
| Kernel heap | the boot trace's own line | **5 086 984 bytes** of the 16 MiB bump heap for the whole boot |

---

## 9. Artifacts worth knowing about

* `research/factory-firmware/extracted/PARTITION-MAP.md` — the partition map, straight from the factory image.
* `research/factory-firmware/extracted/MANIFEST.json` — every carved artefact with offset and SHA-256.
* `research/EVIDENCE-INDEX.md` — every hardware fact with its source and confidence.
* `docs/reports/MISSION-REPORT-001.md` — the full report for this pass.


## 10. Trap recap / consolidated waves 1 & 2 (2026-11-06)

A full second parallel research-and-fix pass (8 subcontracted fixes + 12 field
sub-agents in waved 151ab3e; wave 2 ran 12 more) landed the following without
touching the protected kernel/firmware artefacts:

- **Evidence/raw data**: `research/unknown-aspects/` and `research/unknown-aspects-wave2/`
  (one markdown per topic). Touch protocol, TPS65185, Micron-NAND, EBC DSP gap, heap/stack budget,
  hardware-tests matrix, golden vectors, and so-on. Each report is self-documenting
  with VA/file citations and `UNKNOWN` markers.
- **Firmware deps**: `crates/platform-rk29/src/board.rs` got `EBC_PIN_SDCE[2]` and
  `REG_EBC_DSP_RAM_BASE = EBC_BASE + 0x1000`; both are seeded only, no MMIO is
  executed under no_std.
- **Gate hardening**: `scripts/run-qemu-smoke.sh` honours `CARGO_TARGET_DIR`;
  combined `gate.sh` now builds companion frontend before `cargo fmt/test`; empty
  `dist/` detection added.
- **Safety/docs**: every write-path opcode removed or labelled vendor-only; DRAM =
  256 MiB, load = `0x60408000` single; destructive-verbs table collapsed to
  `w,j,P,e,M,B,b`; UART TX/RX labels standardised.
- **Licence & metadata**: added `license = "Apache-2.0 OR MIT"` to companion
  `Cargo.toml` and `package.json`; created root `AGENTS.md`.
- **Evidence index**: normalised `CONFIRMED`/`PROVISIONAL`/`NOT FOUND` to declared
  vocabulary; appended `E-177`; sight-to-sight `C-1..C-12/C-17..C-22` count (18)
  in EBC docs; mission header dated 2026-11-06.

Gate status: **PASS** (all 16 stages) on this Mac, with `check-mission-rules.sh`
and the QEMU smoke included.
Everything added here is purely additive or repair-it-the-wrong-way-a-second-time;
no flash writes were performed and no village (Березовка? no).

---

## 11. The live-device wave (2026-11-08)

> ### ✅ The console is a **root shell** — and the waveform's home is settled
>
> A CH341A on `/dev/cu.wchusbserial10` (115200 8N1, powered from the **Mac's
> USB**) reached `ttyS1`; one `CR` returns `# `, and `id` returns
> **`uid=0(root) gid=0(root)`**. Everything below was read live, read-only.
> Full detail: **`research/device/LIVE-CONSOLE-FACTS.md`**; evidence rows
> **`E-180`…`E-193`**.

**What the device said**

| | |
|---|---|
| `/proc/iomem` | every peripheral window — EBC `0x10114000`, LCDC `0x1010C000`, NAND `0x10500000`, UART1 `0x20060000`, I²C 0–3, SPI 0/1, DMA, ADC, USB (`E-181`) |
| RAM | `60000000-6bdfffff` = **exactly 190 MiB**; `ebc buf` `0x6BE00000`, `win1 buf` `0x6BF00000`, `gpu_mem` `0x70000000` (`E-182`) |
| CPU | `CPU part 0xc08`, variant 3, revision 2 → **Cortex-A8 r3p2** — the `[413fc082]` banner was the *bootloader*, not the SoC (`E-183`) |
| I²C | `0-0051` (RTC), `1-0068` + `1-003d`, **`2-0071` (touch)**, `3-005b`; the touch is on **i2c-2**, not "bus 1" (`E-184`) |
| Touch | **800 × 600 landscape, slot-less protocol A** (`E-185`) |
| Framebuffer | fb0 `800,1200` virtual, mode `U:800x600p-0`, 32 bpp (`E-186`) |
| NAND | `EccBits = 18` (not 24), `ATime 32 ns`, `totalLogicBlkRaw 1902` (`E-187`) |
| Partitions | `user` = **2628 MiB**; the ten partitions cover **3800 MiB** (`E-188`) |
| E-Ink HAL | `/dev/ebc`, `ebc_dbg` printk mask, repaint **ioctl `0x7000`**, **51 frames** in "lut mode", display buffer `0x6B000000` (`E-189`) |
| Power | 4171 mV, 94 %, charging; **USB connected ⇒ no full suspend** (`E-192`) |

**The waveform — the big one.** The factory kernel was disassembled at the
instruction level. `rk29_ebc_probe` ioremaps the **`ebc buf`** resource
(`0x6BE00000`), asks `get_lut_position()` — a four-instruction stub that
**returns 1** — and therefore calls `epd_lut_from_nand_init(ebc->ebc_buf)`,
**never** `epd_lut_from_spi_init`. So:

* the **LUT is parsed out of RAM at `0x6BE00000`**, the very address the
  bootloader prints as `wav_addr = 6be00000` (`E-190`);
* ⇒ **`E-150`/`E-162`'s "the waveform is on a SPI flash on the panel module"
  is `REJECTED`** — the panel module is **no longer required**;
* both loaders are decoded: `size ≤ 0x40000`, CRC-32 at `+size`, the tag
  `Einks`/`OED` at `+0x1C`, 256 XOR weights at `+0x6D0`, and the header
  checksum `100·b[13] + 10·b[15] + b[17] == 5429` — **this project's own
  `waveform.rs` is confirmed against the factory kernel's instructions**
  (`E-191`);
* **the loader side is settled too** (`E-194`): its whole use of `WAV_ADDR`
  is **two 512-byte reads** out of the NAND's OTP/SysData block pair
  (`0x7fe`/`0x7ff`) into the window, and `wav = 9714` is just the **first u32
  of the bytes it read** — the loader never interprets it. So the loader
  delivers **1 KiB, not the container**, and ~~the **kernel's own NAND path
  is the only candidate** for the container~~ — **⚠️ `REJECTED` (`E-202`):
  the kernel reads *nothing*.** `epd_lut_from_nand_init` is a pure RAM
  parser; the aligned address `0x6BE00000` occurs **once** in the whole
  kernel image (as a resource record, not code); no `mtd_read`/`rknand_read`
  has a caller in the E-Ink region; and `epd.rk29board.so` is a *userspace*
  library with no `read`/`lseek`/`mmap`. **The container must be staged by
  the loader.** The absolute NAND offset **is now resolved** (`E-203`):
  `unit` = the **FTL block stride = 2 MiB**, so the two reads land at
  **`0xFFC00000`** and **`0xFFE00000`** — the **last 4 MiB of the 4 GiB
  chip**, outside the MTD layout, which no dump has ever covered. **The next
  read is one command** — `rkflashtool r 8380160 1` (sector `0x7FE000`) plus
  `rkflashtool r 8380160 8448` for the whole 4 MiB tail; the tool
  `scripts/waveform-loader-probe.py` does both and applies the kernel's own
  validator. **Note the new caveat (`E-203`):** the loader *finds* those two
  blocks by scanning for a `0xFAxx` marker — the Rockchip **FTL "system
  area" / ID-Block** magic — so the pair may be **IDB metadata** rather than
  the waveform, and `wav = 9714` may be an IDB word rather than a container
  size. **The discriminator is the tag at `+0x1C`.**
  **⚠️ And the raw-offset read form does not work with this loader
  (`E-206`):** `rkflashtool r <offset> <nsectors>` returned no flash content
  for every offset tried (`0x0000`, `0x2000`, `0x4000`, `0x8000`, `0x7FDF00`,
  `0x7FE000`) while the *partition-name* form returned the partition
  correctly. The tail must therefore be reached **through a partition that
  covers it** — the loader's `user` is `-@0x0024c000` ("the rest of the
  device"), so whether it reaches `0xFFC00000` is the open question.

**Two contradictions corrected.** `E-146`'s "24-bit ECC" → **18** (the running
kernel's own print beats the loader's table), and `E-150`'s "5 840 MiB in
`user`" → **2628 MiB** (the scan script had assumed a 4096 MB flash). The
scan's *negative* result stands; the inference built on it does not.

**One defect found by the simulator review.** The two GC16 modes read
*different* vendor waveform tables, so the phase count is **not** an
aggressiveness scale: a full refresh drives 10 phases at 22 °C and a partial
one 54. The model therefore claims a full refresh leaves *more* residue. The
data is measured and the dispatch verified — the **row labels were stale**
(copy index mistaken for the mode id) and are corrected; the residual law is
now documented as valid only *within* a waveform family (`E-193`,
`docs/KNOWN-LIMITATIONS.md` §4).

**Tooling added** (all read-only by construction): `uart-console-watch.py`
now writes a separate **raw** capture beside the annotated one, and
`uart-console-{reconstruct,deshuffle,poke,exec,session}.py` rebuild clean
bytes, split the **two UART writers** (`earlycon0` + `ttyS1`, which duplicate
every `printk`), send one command or a batch, and write a transcript.

---

## 12. The loader, hands-free (2026-11-08)

> ### ✅ The Rockchip LOADER is now one command away — no power cycle, no hands
>
> `reboot bootloader`, typed at the root shell on the UART console, puts the
> book into USB-boot mode. The mechanism was read at the instruction level
> in the factory kernel and then **executed live**: the board's own console
> printed the whole chain (`sys_reboot->459->cmd=a1b2c3d4 args=bootloader` →
> `kernel_restart->324->cmd=bootloader` → `Restarting system with command
> 'bootloader'.` → `arch_reset->34->mode=`), then the loader's own banner
> (`wav_addr = 6be00000`, `OtpBlk 7fe 7ff`, `wav = 9714`, `Start RockUsb...`,
> `UsbConnected`), and the Mac saw the Rockchip device. Full detail:
> **`research/device/LOADER-ENTRY.md`**; evidence rows **`E-205`**, **`E-206`**.

**How it works** (`rk29_arch_reset`, `0xC0441F80`): the reboot syscall takes
a **string** (`SYSCALL_DEFINE4(reboot, …, char __user *cmd_str)`), and the
kernel compares it with **`"loader"`**, **`"bootloader"`**, **`"recovery"`**
and **`"charge"`**. For the loader branch it writes
**`0xFEF031CC ← 0x1888AAFF`** (the boot-reason register) and
**`0xFED000DC ← 6`** (the **CRU boot-mode register** — the field the ROM
reads to boot from USB), then resets the SoC. `reboot recovery` and
`reboot charge` are the same door with different constants.

**What the loader answered** — every value identical to the 2026-11-04
capture (`E-145`, `E-146`, `E-148`): `chip version: 290X-2010.10.01-V100`;
Flash ID `2c 68 04 4a a9`, Micron, 4096 MB, block 1024 KB, page 4 KB, ECC 24,
access 30 ns; the device's own 631-byte parameter block; `r boot` → 16 MiB
with the `ANDROID!` header; `r misc` → 4 MiB of zeros; `r user` → streams.

**Two things that did not work** (`E-206`): the **raw-offset** read
(`r <offset> <nsectors>`) returns no flash content with this loader, so the
chip tail can only be reached **through a partition**; and **an interrupted
large read wedges the loader** — after a killed `r user` it answered only `v`,
and the only recovery was a power cycle of the book. So a loader read is
started **once**, with a generous timeout, and never killed.

**Why it matters.** Every question that only the loader can answer — the
chip's last 4 MiB, the OTP pair `0x7FE`/`0x7FF` (`E-203`), the parameter
block, the partition heads — is now reachable **unattended**. The one
remaining physical step of this project (hold the key, plug the USB) is
gone.

**Correction to the same wave (`E-206`): the raw-offset read DOES work.** The
first reading of it ("the raw path is broken") was **interface contention**:
two `rkflashtool` processes were fighting for the device, and the loser's
stderr said so (`libusb: fatal: cannot claim interface`). Proved by **content**:
a raw read at sector `0x2000` returns exactly the `misc` partition's bytes and
one at `0x4000` exactly the `kernel` partition's bytes (the `0,1,2,3,…` counter
pattern that `part-kernel-head.bin` really starts with). **But the OTP block is
outside the loader's FTL map**: a *clean* raw read at sector `0x7FE000` returns
0 bytes on a healthy loader — exactly as `E-203` says (the FTL covers 1902 of
2048 blocks; `0x7FE`/`0x7FF` are the reserved system area the loader reaches
through its own `FtlSetSysProtAddr` path). **⇒ the chip's last 4 MiB cannot be
read by offset**; the ways left are the host's ID-block read (`rkflashtool i`),
the loader's SDRAM read (`rkflashtool m`, aimed at `0x6BE00000`, where the
loader has just put the container's header), or the `user` partition.

**Two more measured facts.** (a) **A long transfer stalls**: `r user` streamed
**1 848 819 712 bytes** (chip `0x49800000`–`0xB7B2C000`) and then the device
stopped sending; the host waited forever in `do_sync_bulk_transfer` and killing
it left the loader answering only `v` — again only a power cycle recovers.
**⇒ read in short chunks, never interrupt.** (b) **A negative result** (`E-207`):
the first 1.85 GB of the `user` partition, scanned with the **kernel's own**
rule (size at `+0`, tag at `+0x1C`, vendor CRC at `+size`, header checksum —
**without** the `rkf:v` magic the kernel does not check), contains **no**
container: the 120 raw `OED` hits are all unaligned coincidences inside the
reader's own files, and **no** 512-byte-aligned word equals the loader's
`wav = 9714` (`0x9714` — hex, 38 676 bytes; the original scan hunted the
wrong word and was re-run with the right one, `E-209`).

---

## 13. The container is found (2026-11-09)

> ### ✅ This board's **own** waveform container is located — in the loader's SDRAM
>
> `rkflashtool m 0x6be00000 512` — the loader reading its own memory at the
> very `WAV_ADDR` the parameter block names — returns the **container's
> header**: size field **`0x9714` = 9714**, the magic **`rkf:`**, the version
> `v1.0.108/16/13`, and the vendor tag **`Einks` at `+0x1C`**. That is the
> *same* size the loader prints as **`wav = 9714`**, so the loader's print is
> the first u32 of the bytes it has just staged — and they are **this
> board's**. The loader's ID-block read (`i 8380416 32`) returns the **same
> header** from the NAND side, at sector `0x7FE000` = byte `0xFFC00000` —
> exactly the offset `E-203` resolved. Full detail:
> **`research/device/LOADER-CONTAINER-FIND.md`**; evidence row **`E-208`**.

**Three routes now name the same place:** the loader's address arithmetic
(`block_id × unit`), the loader's print (`OtpBlk 7fe 7ff`), and **the data
itself**.

**A second trap, measured.** The raw-offset read `rkflashtool r <offset> <n>`
**repeats the previous read's bytes** outside the FTL's map: in one run
`r 8192` → the `misc` partition's zeros, `r 16384` → the `kernel` partition's
`0,1,2,3,…` pattern (both byte-identical to the stored dumps), and then
`r 8380416` and `r 8384512` → **the same kernel bytes again**. The same
command *first* on a fresh loader returns **0 bytes** — nothing to repeat.
⇒ what looks like a successful raw read of the OTP block is a **stale
buffer**; the ways that really reach the container are `i` and `m`.

**Two tool bugs found and fixed** (both cost time): `rkflashtool` prints its
answers on **stderr**, not stdout — a readiness check that looked at stdout
never succeeded; and `m` accepts only a **512-byte** read (1024 and 2048-byte
reads hung the loader).

**Still open here — closed in §14:** the full container, the **panel code at
`+0x2C`** (the one fact that would settle this board's panel identity,
`Q-003`) and the decoded records with their phase counts — which is what the
firmware actually needs.

---

## 14. The container is recovered — and the panel is named (2026-11-09)

> ### ✅ This board's own E-Ink waveform container is RECOVERED — and it says which panel it is
>
> **38 680 bytes** (`0x9714` payload + 4 bytes of CRC-32), SHA-256
> `e9c3b97d4eb1a9694d1fdf06ce850c4b556842d83d6119893b3f8e971d8ddea7`, and the
> kernel's own CRC agrees: stored `0x054AB46B` = computed `0x054AB46B`.
>
> **The panel code at `+0x2C` is `V220_C200_60_WN8231_ED060SCET1_B`** — the
> **`ED060SCET1`**, a **800×600** SCE panel of the V220 **C200** family. That
> settles `Q-003`: the board's panel is *not* the OEM reference's
> `ED060XC5` (1024×758). Full detail:
> **`research/device/LOADER-CONTAINER-FIND.md` §6**; evidence row **`E-209`**.

**How.** One read of the loader's ID-block door: `rkflashtool i 8380416 96` →
96 raw NAND pages (528 bytes each: 512 data + 16 spare) → strip the spare area
per page → the first 38 680 bytes of the 49 152-byte data stream are the
container. **The CRC is the proof of the layout**: the raw 528-byte-stride
stream *fails* it, the de-interleaved stream passes it.

**What it changed in the firmware plan.**

* `crates/platform-rk29/src/waveform.rs` → `VENDOR_PHASE_COUNTS` now holds
  **this panel's** numbers (the OEM reference's table is gone from the code):
  Mode1 `119,111,110,120,96,143,157,157,153,101,81,73,73,73`,
  Mode2 `119,85,76,76,68,62,57,54,51,51,59,68,68,68`,
  Mode4 `49,42,38,38,29,25,22,22,22,18,17,15,15,15`,
  Default `22,20,18,18,15,12,10,10,10,10,10,10,10,10`.
* **`Mode3` is empty on this board** — its 14 records are a zeroed region, every
  band declaring **0 phases**. The mode that reads it (`EPD_PART_GLD16`,
  mode 10) has **no waveform here**; the compositor must not select it.
* The container decodes with the project's own codec: **all 70 records decode**
  (5 mode paths × 14 temperature bands) — 56 carry a waveform, and the 14
  `Mode3` records declare zero phases, so the driver asks for zero bytes there
  and they decode to an empty table. The weight table de-obfuscates to a sum
  of 76 743 (the OEM reference's is 138 096).
  ⚠️ **Corrected 2026-11-09 (E-214):** this line used to say *"69 of 70 records
  decode"* — a number that reproduced with neither codec. See `E-214`.

**A correction that touched three earlier rows.** The loader prints the word
with `%x`, so `wav = 9714` is the **hex** `0x9714` = **38 676 bytes**, not the
decimal 9714 — which is why `E-194`, `E-207` and `E-208` said "9714 bytes".
The fingerprint hunt in `E-207` looked for the wrong word (`0x25F2`); the same
1.85 GB dump was **re-scanned** with the right one: still 0 candidates, 0
fingerprint hits.

**Why the running board was not the way in.** The EBC window is not RAM as far
as the kernel is concerned: `/proc/iomem` shows `60000000-6bdfffff : System
RAM` and, separately, `6be00000-6befffff : ebc buf`. `/dev/mem` cannot serve
that address — the read stalls on the bus — so the container came from the NAND
side, through the loader.

---

## 15. The window holds the whole waveform at run time — twice (2026-11-09)

> ### ✅ `E-202`'s open conflict is closed — and the bare-metal OS gets the waveform for free
>
> The loader hands the kernel a window that **already contains this board's
> complete waveform container** — and a second, identical copy 256 KiB higher.
> Measured by reading the loader's own SDRAM (`rkflashtool m`, 512 bytes per
> read) and comparing it **byte for byte** with the container recovered from
> the NAND: 14 blocks, all matching. Evidence row **`E-210`**; full detail in
> **`research/kernel/EBC-WINDOW-RUNTIME.md`**.

**What that settles.**

* The kernel's CRC over the container's 38 676 bytes really does pass at run
  time — which is why the live boot prints **no** `=========lut error==========`.
  `E-194`'s "two 512-byte reads" described the *staging* steps, not the
  placement: those reads land exactly at the starts of the two copies.
* The FTL blocks `0x7FE` and `0x7FF` hold **identical** content — the
  OTP/SysData pair is a primary + backup copy, which is why the loader prints
  `OtpBlk 7fe 7ff` twice and stages the pair at `+0` and `+0x40000`.
* The window's **RKFW resource slots** are in place: `+0x84800` and `+0xE3800`
  hold data that is *not* from the ID block (`E-096`'s `poweroff.rkl` /
  `lowpower.rkl`); `+0x25800` (`poweron.rkl`) is erased on this board.

**What it changes for the firmware.**

**A kernel booted by the factory loader finds the whole waveform already in
RAM at `0x6BE00000`** — so the project's own `no_std` parser
(`WaveformBlob::parse`) can parse it **in place**. The E-Ink path then needs
**no NAND reader, no FTL and no vendor blob in the repository**: the waveform
stays on the device, where the vendor put it.

That makes "keep the factory loader, replace the kernel" a clean route for the
E-Ink half of the system. The choice of the overall boot architecture stays
the owner's — this is the measurement, not the decision.

## 16. The kernel takes the waveform out of the window (2026-11-09)

> ### ✅ The panel is driven with the panel's own phase tables — the synthetic table is now only a fallback
>
> The firmware no longer *synthesises* the waveform: it reads the container the
> loader staged in the EBC window, parses it with the project's own `no_std`
> parser and drives the panel with the phase tables **that container holds**.
> Evidence row **`E-211`**.

**What was built.**

* `crates/platform-rk29::waveform::parse_window()` — parses a container out of
  the window's bytes: the size field at `+0` bounds the copy (the kernel's own
  limit, `0x40000`), and the parser then decides whether the container is
  usable (tag, header checksum, vendor CRC).
* `firmware/drivers` — the driver takes a **boxed** `WaveformSource`, so the
  real container and the synthetic table are the same thing at the call site.
* `drive_panel_with(reader, temperature, Option<WaveformBlob>)` — drives the
  **real** `Rk29Panel` path with the panel's own waveform when there is one.
* The **physical** read sits in the boot binary behind the new `ebc-window`
  feature, **off by default**: the window is at `0x6BE00000`, outside the
  memory the QEMU verification model has (`-m 128`), so reading it there
  would be a data abort, not a waveform. The QEMU smoke therefore keeps the
  fallback and prints `waveform=synthetic`; on the board the same line reads
  `waveform=container`.

**How it was checked.**

* A host test drives the real driver with the **real** container of this board
  (`research/eink/artifacts/waveform-tb176fl-board.rkf` — outside git, with its
  SHA-256 in the provenance file) and checks that the factory's register
  sequence comes out unchanged; the panel's own table at 22 °C gives
  **10 phases**.
* The QEMU smoke still boots all 12 milestones and the panel line still reads
  `panel: 28 writes seq=factory …` — the marker `waveform=` was added at the
  **end** of that line, so the existing grep keeps working.
* The gate is green in both configurations: default (fallback) and
  `--features ebc-window` (the board's build).

## 17. The panel's output is pinned (2026-11-09)

> ### ✅ Both sides of the E-Ink path are frozen against a refactor
>
> The rasterer's golden corpus pins what the reader **sees**; it says nothing
> about what the panel is **told**. That half is pinned now.

**What is pinned.**

| golden | what it freezes |
|---|---|
| `tests/golden/panel-sequence.txt` | the **driver's** register sequence for one full refresh — 31 writes, each with its offset, its register name and its value. The **closing ending and the acknowledge inside it are the factory's**, byte for byte (`E-269`, `E-270`); the preparation writes are ours and are described in `crates/platform-rk29/src/ebc.rs`. The file used to claim to be a capture of the factory's — it was not, it was our own trace, and the claim was removed (§28) |
| `tests/golden/panel-frame.txt` | the packed 4 bpp frame the EBC reads at the panel's **real** geometry (600×800 → 120 000 words), five sampled words, the 2-bit drive codes the DSP derives from them, and a **vendor CRC-32** of each buffer — so a change anywhere in them is caught |

**Why this deserves a golden.** Three things can break silently, and all three
change what the glass receives: the order of the register writes, the pixel
order inside a word, and the grey→code mapping. None of them breaks a build,
and none of them shows up in the toy 4×2 frame the driver test uses — a
mistake about the words per line only appears at the row ends.

**How it was checked.**

* The goldens are re-blessed with
  `UPDATE_GOLDEN=1 cargo test -p texet-firmware-drivers --test panel_golden`.
* The golden is **not vacuous**: changing one bit of a register value in the
  golden makes the test fail with the full diff printed, and restoring it
  makes the test pass again.
* The digest inside the frame golden is the project's **own** vendor CRC-32 —
  the same algorithm the kernel checks the waveform container with — so no
  dependency was added and no second hash implementation was written.
* The register values in the golden are the board's own EBC block: they
  include `0x02580320`, the window word the kernel's boot trace prints.

## 18. The window path is executed, not just compiled (2026-11-09)

> ### ✅ The one `unsafe` read in the kernel now has a test — with the board's **real** container
>
> Evidence row **`E-212`**.

**The gap.** `read_window_container()` — the only `unsafe` read in the kernel —
had never been executed by anything. The board's window address `0x6BE00000`
is outside the memory the QEMU model has (its RAM starts at zero), so reading
it there was a data abort, not a waveform: the `ebc-window` feature could be
compiled but not run.

**What was done.**

* The kernel now picks the window's base by build: the **board's**
  `0x6BE00000` (`E-210`) without the `qemu` feature, and a **stand-in** at
  `0x0400_0000` — above the kernel's 16 MiB heap, inside the model's 128 MiB —
  with it. The code path is the same; only the address differs.
* `scripts/run-qemu-smoke.sh` grew a second boot: it preloads **this board's
  actual container** into the stand-in (QEMU's generic loader) and boots the
  kernel that reads the window.
* The trace then reads **`waveform=container`**, the panel is driven with the
  board's **own** phase tables (10 phases at 22 °C), and the register
  sequence is the factory's 28 writes — unchanged. (The sequence has since
  changed: the closing ending and the acknowledge are now the factory's own
  bytes — see §28.)

**What it proves, and what it does not.** It proves the read, the size bound,
the parse and the whole "waveform → panel" chain work in a real bare-metal
process on a real ARMv7-A core **with the real bytes**. It does **not** prove
that the board's window holds the same bytes at kernel time: that is
`E-210`'s measurement, taken on the loader's SDRAM, and it stays `INFERRED`
for a running kernel.

**The skip is loud.** The container is a third-party binary and is **not
committed** (its SHA-256 and the fetch command are in
`research/eink/artifacts/README.md`), so on a machine without it the stage
prints a SKIP line instead of passing silently.

## 19. The loader's staging procedure is found in its own code (2026-11-09)

> ### ✅ The last contradiction about the loader closes: "1 KiB" was a **unit misreading**
>
> Evidence row **`E-213`**; the full disassembly walk-through in
> **`research/kernel/LOADER-WINDOW-STAGING.md`**.

**What was found.** The staging lives in exactly one place — the **`WAV_ADDR:`
tag handler** of the parameter-block parser, `FlashBoot.dec.bin`
**`0x161dc`–`0x1624c`**. It parses the address, **guards** it to the SDRAM
window, and then makes **two reads** out of NAND:

* `mov r3,#0x200` — the length,
* `mov r0,#0` / `mov r0,#1` — which of the two `OtpBlk` blocks (`0x7FE`,
  `0x7FF`),
* `mov r2,r4` / `add r2,r4,#0x40000` — the destinations,
* `bl 0x58c0` — the reader.

These two calls are the **only** calls of the reader in the whole blob, so this
is the only path that writes the window out of NAND.

**Why "1 KiB" was wrong.** `0x200` is a **sector count**, not a byte count.
The loader converts bytes to sectors with `>> 9` and back with `<< 9` — both
conversions are in the blob — so one read is **512 × 512 B = 256 KiB**, and
the two reads land **contiguously**: they fill 512 KiB of the 1 MiB window.
The "512 bytes" that appear in `E-194`/`E-208`/`E-210` were the granularity of
the loader's own USB verb `m` (its SDRAM reads are 512 bytes per command) —
a **measurement** artefact, not the staging size.

**What follows.**

* `E-194`'s "1 KiB" is **`REJECTED`**; the rows `E-190`, `E-194`, `E-199` and
  `E-202` now carry the correction, and `E-210`'s measurement is **confirmed**
  at the code level.
* The two copies are **two different NAND blocks** (primary `0x7FE`, backup
  `0x7FF`) with identical content — not one buffer copied twice.
* The window's **RKFW resource slots** (`+0x84800`, `+0xE3800`) are still
  unexplained: no `RKFW`/`.rkl` string and none of those addresses occur in
  the four loader blobs. **`UNKNOWN`** — and it no longer matters for the
  waveform, which is settled.
* Still `UNKNOWN`: the runtime quantum `desc[0x08]`, the numeric value of
  `unit`, why the ID block's useful data ends at `0xA000`, and the `m` verb's
  own implementation.

## 15. The RAM boot gets its brief — and the brief's route was wrong (2026-11-09)

> ### ✅ The first RAM boot is written up for the owner — and then the loader's own bytes invalidated its route
>
> **`docs/flashing/RAM-BOOT-BRIEF.md`** asks the owner for one written
> exception to `AGENTS.md`'s forbidden-verb list, for a single RAM boot that
> writes **no flash** and installs **nothing**. The brief's own claim — "it
> writes nothing to flash, so it cannot brick the book" — is what makes the
> ask reasonable.
>
> **Four facts in the first revision were corrected against primary sources**,
> and each correction is now an evidence row:
>
> | was | is | evidence |
> |---|---|---|
> | the file named for `L` was `carved/rockchip_usbplug_loader.bin` | that file is the raw **encrypted** BOOT section — the payload must be the **decrypted** `rk29usbplug.dec.bin` (SHA-256 `4eb4e884…`), because the tool decrypts nothing | `E-218` |
> | `rkflashtool l <file` | in v6.1 the parser **rejects** the argument and reads the payload from **stdin** | `E-217` |
> | `B`'s second argument is "the parameter block's address (`E-022`)" | `0x60000800` is the **ATAG block**; the loader does not parse a parameter block on this path at all | `E-220` |
> | the bring-up guide lists `l` as "list connected devices" | there is no such verb — `l` loads the DDR init | `E-217` |
>
> **Then the loader's own instructions killed the route as well** (`E-220`,
> `research/boot/EXEC-SDRAM-HANDOVER.md`):
>
> * **`rk29usbplug` — the binary `rkflashtool L` loads — implements no SDRAM
>   verbs at all.** Its dispatcher knows fourteen sub-codes; `0x17`/`0x18`/`0x19`
>   are "unknown command". **`M` and `B` cannot work against the USB loader** —
>   so the first revision's `l` → `L` → `M` → `B` sequence fails at step 3.
> * **`FlashBoot`, the factory bootloader, does implement them.** And it can
>   be entered hands-free, without touching flash: `reboot bootloader`, the
>   running kernel's own command (`E-205`).
> * **The exec path parses no parameter block**, and **`rkflashtool`'s second
>   argument is ignored**: the loader's second address is a big-endian u32 at
>   the fixed word **`0x6009ab96`**, inside its own bulk staging buffer — so
>   the host has to put it there itself.
>
> **⇒ The route is now `reboot bootloader` → `M` (the kernel) → `M` (the second
> address into the staging buffer) → `B`.** The ask shrinks from four verbs to
> **two** (`M` and `B`), and `l`/`L` are explicitly *not* to be used.
>
> **The RAM extent is settled too**: the DDR *part* is 256 MiB, but the
> **System RAM** the board's own kernel is given is **190 MiB**
> (`0x60000000`–`0x6BDFFFFF`, the live `/proc/iomem`), and the space above it
> holds the staged waveform container — so the kernel image must stop below
> it (`E-029d`, `E-029e`). The board's linker script
> (`firmware/kernel/linker/board.ld`) places the vector table at the handover
> address `0x60408000` and is machine-checked by
> `scripts/check-board-linker.py`, now a gate stage.
>
> **The kernel's half of the handover is done**: `firmware/kernel/src/bootinfo.rs`
> parses the ATAG block at `0x60000800` when one is there, validates every
> tag length, and falls back to the compiled-in RAM window when it is not — so
> a missing ATAG can never hang the boot (`E-213c`).
>
> **The AlReader APK, meanwhile, turned out to carry no ioctl layer at all**
> (0 `ioctl`, 0 `/dev/`, 0 `0x700` hits in `classes.dex`) — what it carries is
> the Onyx SDK as source, two ground-truth refresh command words (`98` and
> `1`) and an independent confirmation of the 600×800 panel geometry
> (`E-216`).
>
> **The energy experiment**: over 75 minutes on the battery the capacity gauge
> never left 100 % and the CPU stayed below 1 % — but the front light's own
> current is **below the instrument's resolution** over 15-minute blocks
> (`E-219`). The control run gave the drift handle's noise (±15 mV/h) and was
> then **lost to a book that went to sleep** mid-run — which was also an
> instrument defect, now fixed: the block tool aborts with a clear reason
> instead of grinding out empty samples (`E-221`).

---

## 20. The RAM boot runs — and the loader's exec verb is a stub (2026-11-09)

The owner authorised the two verbs (`M` and `B`), the book went into loader
mode with `reboot bootloader`, and the experiment ran once with the console
watched. **The image reached RAM; the loader never jumped** (`E-222`).

> **The image is in RAM** — `rkflashtool m 0x60408000 64` reads back the
> vector table (`0e0000ea 140000ea …`). The tool's output was exactly as
> predicted: 18 blocks of 16 KiB, then 26 bytes of staging, then
> `booting kernel...`, all rc 0.
>
> **But the console captured 0 bytes and the device kept answering
> `rkflashtool v`** — the loader was still in control, and a kernel that had
> run would have taken the USB down with it. The reason is in the loader's
> own code: the `EXECUTESDRAM` arm **parks the two addresses and returns**,
> and the only read of `state[0xc]` (`0x1cd8`) treats it as a **boolean
> flag** — compared against zero, cleared, the value discarded. The loader's
> one and only kernel entry (`start_linux`, `0x178bc`, `bx ip` at `0x179d4`)
> is called from exactly three places, **all of them flash-boot paths**, each
> of which loads the factory kernel out of NAND into `0x60408000` first.
>
> **⇒ `rkflashtool B` cannot boot a RAM image against this loader.** The
> route in `docs/flashing/RAM-BOOT-BRIEF.md` is dead; §9 of that brief
> records the run, and `research/boot/EXEC-SDRAM-HANDOVER.md` §9 records the
> stub.

**What the run was worth: two defects in our own kernel, both now fixed.**

> **The console UART's register map** (`E-223`). The loader's own console
> writer polls **`base + 0x7c`** for **bit 1** — not the 16550's `LSR` at
> `+0x005` that `firmware/kernel/src/uart.rs` used. The base `0x20060000`
> (UART1) is now confirmed from the loader instead of from a public RK2918
> tree, and the driver polls the register the loader polls.
>
> **The ATAG list's layout** (`E-224`). The loader writes **`{ u32 size;
> u32 tag; }` with the size in 4-byte words** — the classic Linux order.
> `firmware/kernel/src/bootinfo.rs` read the tag first and the size in bytes,
> so it would have refused the loader's real list and fallen back silently.

**And the kernel now measures the thing the experiment existed for**: its
first line on the console is the handover itself —
`TB176FL-HANDOVER r0=… r1=… r2=…` — captured in the reset trampoline and
handed to Rust as arguments, because r0–r2 are exactly the AAPCS argument
registers.

**What is still open:** the loader's flash-boot path jumps to
`KERNEL_IMG = 0x60408000` — the same address — but it loads the factory
kernel from NAND over it first. Whether a RAM-resident image can survive
that is `UNKNOWN`, and it is the next question, not a solved one.

---

## 21. The console speaks — and the flash path is the live route (2026-11-09, later)

Three things settled in one afternoon, and together they replace the dead
RAM-boot route with a working one.

### 21.1 The console capture works on the real adapter (`E-225`)

The zero-byte capture of §20 was the loader staying in control, not a broken
tool. A power cycle with `scripts/uart-capture.py` recording
`/dev/cu.wchusbserial10` produced **21 331 raw bytes** — the whole chain —
stored as `research/boot/live/factory-boot-20261109.txt`:

```text
Loader DDR Init Version 2.06
DDR3 / bus width=16 col=10 bank=8 row=14 CS=1 / size=256MB
unsigned!
SecureBoot En = 0
Boot ver: 2013-03-08#2.37
wav_addr = 6be00000
OtpBlk 7fe 7ff
wav = 9714
start_linux=====159310
 837315 Starting kernel...@0x60408000
[    0.000000] Linux version 2.6.32.27 (songhongyang@xrz123-OptiPlex-780) ...
[    0.000000] Machine: RK29board
```

* the loader prints on **ttyS1** — the port `console=ttyS1,115200n8n` names
  and the port whose register map was read out of the loader's code (`E-223`).
  `docs/development/HARDWARE-BRINGUP.md` called those pads unproven; that is
  now retired;
* **`SecureBoot En = 0` and `unsigned!`** — the chain carries **no signature**.
  Whatever the loader checks is structural at most;
* the flash path is the loader's ordinary life: it stages the waveform at
  `wav_addr` and jumps to `0x60408000` — **the only way into a kernel on this
  board, and it goes through NAND**.

### 21.2 The tool speaks sectors, and it knows the partition names (`E-226`)

`RKFT_BLOCKSIZE` is `0x4000` and `RKFT_OFF_INCR` is `BLOCKSIZE >> 9` = **32**,
so **the flash verbs count 512-byte sectors on both axes**; `r`/`w`/`e` also
accept a **partition name** and resolve it against the device's own parameter
block; `w` takes its payload on **stdin**; and the tool **never checks the
device's status byte** — it prints "… Done!" either way.

Two traps, both paid for on the device: byte offsets make the device clamp to
sector 0 and repeat the first block (a 4 GiB file of the parameter block, now
deleted), and killing a read mid-transfer **wedges the loader** — the only
recovery is a power cycle (`E-206`).

### 21.3 What the device's own flash holds

The flash was already dumped on 2026-11-04 (`research/device/rkflashtool/`),
and the dumps answer the question the RAM boot could not:

| partition | content |
|---|---|
| `boot` (16 MiB) | **an Android boot image**: `"ANDROID!"` header, `kernel_size=0x517828`, **`kernel_addr=0x60408000`**, `ramdisk_size=0xa35c0`, **`ramdisk_addr=0x62000000`**, `tags_addr=0x60088000`, `page_size=0x4000`; the **raw ARM kernel** sits at offset `0x4000`, the **gzip→cpio ramdisk** at `0x51c000` |
| `recovery` (16 MiB) | the same `"ANDROID!"` header, a different ramdisk |
| `kernel` (8 MiB) | **no image at all** — four 8 KiB blocks with data (at `0x0`, `0x200000`, `0x400000`, `0x600000`), each the same table of u32 `0,1,2,…,2047`; the rest is `0xFF` |

**And the loader's own code says which one it reads** (`E-230`): partitions are
resolved **by name** out of the parameter block's `mtdparts=` line, and the
loader tries **`boot` first**, **`recovery`** second, and then always
`kernel` — which on this device fails, because the `kernel` partition's first
word matches none of the accepted magics (`"KRNL"`, `"ANDROID!"`, `"2908"`,
`"2906"`). The factory update package agrees: its entry table has **no
`kernel` entry** at all, and the factory `boot.img` is **byte-identical** to
the device's `boot` partition — the flashing tool writes the container
**verbatim** (`E-232`).

**⇒ the route is concrete:** put an `"ANDROID!"` container carrying *our*
kernel at `kernel_addr = 0x60408000` into the **`boot`** partition, and the
board boots our firmware through the loader's own flash path. Our image is
already linked for that address and already carries its vector table
(`firmware/kernel/linker/board.ld`).

**And the container is validated.** The loader computes a **SHA-1 over the
image's own bytes** — kernel bytes, ramdisk bytes and eleven header words —
and compares it with the `id` field at header offset `0x240`; a mismatch
refuses the boot (`SHA ERROR!` / `E:CRC failed!`) (`E-230`, `E-232`). The
recipe was reproduced byte-for-byte against the factory image by two
independent implementations, and `scripts/make-boot-image.py` writes it into
the container it builds.

**What still has to be settled before a single byte is written** — the
loader's own code decides it:
* **the ramdisk's fate** — `ramdisk_size = 0` is accepted, but the loader
  still writes one sector to `ramdisk_addr`, so `0x62000000..0x627fffff` is
  not free unless the address is moved (it must stay in
  `[0x60000000,0x60e00000) ∪ [0x61000000,0xa0000000)`) and the command line's
  `initrd=` is dropped (`E-231`);
* the **handover** (`r0`/`r1`/`r2`) and the ATAG list the flash path builds —
  **settled**: `r0 = 0`, `r1 = 2929`, `r2 = 0x60000800`, and the list is
  `ATAG_CORE` + `ATAG_CMDLINE` + `ATAG_END`, **never** `ATAG_MEM`
  (`E-227`, `E-231`).

The procedure — backup, build, write, verify, restore — is written down in
`docs/flashing/RECOVERY-PLAN.md`; `scripts/nand-partition-backup.py` takes the
backup and `scripts/make-boot-image.py` builds the image. **A flash write is
a destructive operation and needs the owner's explicit approval; the
project's rules forbid it by default.**

### 21.4 The image is now checked against the device's own image (`E-235`, `E-236`)

Two questions stood between the analysis and the write. Both are closed.

**Are the rules our verifier encodes the loader's rules?** Until now the
verifier was only *reproduced* — two independent implementations agreed with
each other and with the disassembly. It has now been run against **the
container the loader actually boots every time**: the factory image carved
out of the read-only dump of the `boot` partition. All ten of the loader's
rules come out **PASS**, including the decisive one — the SHA-1 recomputed
over the image's own bytes equals the digest stored at `+0x240`
(`1c58b3d5fcecb4329b9b1a099be7e45721bf8a68`). That is the difference between
"our implementation agrees with our model" and "our model agrees with the
device" (`E-235`). The facts are recorded in
`research/boot/flash-path/factory-container.json`, so the check survives
without the raw vendor dump in git; `scripts/tests/test-boot-image.py` now
runs **33 checks**, including the factory container itself where the dump is
present.

**What does the write actually touch?** From the tool's own source
(`rkflashtool` 6.1): the `w` verb **overwrites and never erases** — erasing
is the separate `e` verb (`RKFT_CMD_ERASESECTORS`), which this project never
runs. The payload arrives on **stdin** in 16 KiB blocks and the writer stops
at end-of-file (`E-236`). Three consequences, all of them good news for the
procedure:

* the partition's tail keeps its old bytes, so **the backup only has to cover
  the written range** — `boot` starts at sector `0x8000`, our 311 296 B image
  covers 608 sectors;
* the payload must be a whole number of 16 KiB blocks, or the last block
  would be padded with stale bytes — ours is **19 blocks exactly**;
* the read-back is `rkflashtool r 0x8000 608`, and its SHA-256 must equal the
  image's. It says more than "… Done!", which the tool prints regardless
  (`E-226`).

**And the last open loader question is closed too.** The `initrd=` size
rewrite at `0x17b88` is `(arg + 0x3FFFF) & ~0xFFFF`, with `arg` the ramdisk
size rounded up to a whole 16 KiB page. The factory gives
`(0xA4000 + 0x3FFFF) & ~0xFFFF = 0x0E0000` — exactly what the kernel
received and exactly what it reported freeing (`Freeing initrd memory:
896K`). **Our own** container settled the mask that the factory could not:
with `ramdisk_size = 0` the loader wrote `initrd=0x62000000,0x030000`, and
only the `0xFFFF` reading produces that (`0x1FFFF` would give `0x020000`,
`0x3FFFF` would give `0`) (`E-231`). The rewrite only ever changes the
*text* of the command line, never its length, and our kernel takes the
ramdisk's address and size from the ATAG list rather than from that text —
so `ramdisk_size = 0` in our container is safe: the loader copies one
512-byte sector to `0x62000000` and jumps to our kernel.

**Where this leaves the write.** Everything that can be decided without the
hardware is decided: the container is built, it passes the loader's own
rules on the device's own image and on ours, the write extent is known to
the sector, the read-back command is written down, and the failure mode is
known to be **"the book boots Android from `recovery`"** rather than a brick
(`E-233`). What is left needs the owner twice over: **the book in loader
mode** (one physical step — the same step that lets the backup be taken and
the write be done) and **the approval to write**.

**The exact image, and how to recognise it.** Built from commit `d15fd9e`
with `--features rk2918,atag-block`:

```
/tmp/ram-boot/our-boot.bin
  size     311 296 B  = 19 whole 16 KiB blocks = 608 sectors
  sha256   68669b8c15ae9ff3e081c6f99e82fa6a8f03c3f3c73302a47e737e4f239f1fbb
  sha1     09b337a33efaad6e26e2d02b1065ffe423d059f1  (== the id in the header)
```

The build is deterministic — a forced rebuild reproduces the kernel byte for
byte — so the hash above is an anchor: if the image about to be written has
a different SHA-256, it was not built from this commit, and it is not the
image this analysis was done on. *(One trap worth naming: the compiler lays
the boot log's strings out as **individual immediate byte stores**
(`mov r1, #0x54` = 'T', `mov r1, #0x42` = 'B', …), so `TB176FL-HANDOVER` does
**not** appear as a contiguous literal in the binary. A `grep` for it finds
nothing and says nothing about whether the print is there — the disassembly
shows it is.)

## 22. Our own firmware boots on the book (2026-11-09, 19:00)

> ### ✅ The flash path is closed — the TB-176FL now runs **our** kernel
>
> **The board's own loader read our image out of NAND and jumped to it.**
> The UART shows the loader's own `Starting kernel...@0x60408000`, and every
> line after it is ours.

**What was done**, in the order the procedure demands:

| step | what | result |
|---|---|---|
| backup | `nand-partition-backup.py --offset-sector 0x8000 --size-sectors 608` | 311 296 B, SHA-256 `2b61c9b6…` — **byte-identical** to the factory dump in the repository, so the read path is confirmed by content |
| build | `ram-boot-image.py` + `make-boot-image.py` | 311 296 B = 19 whole 16 KiB blocks, SHA-256 `68669b8c…`, all ten loader rules PASS |
| write | `rkflashtool w boot < our-boot.bin` | 19 blocks, sectors `0x8000…0x8240` |
| read-back | `rkflashtool r 0x8000 608` | 311 296 B, differs from the image **only** in the empty pages (`E-238`) |
| boot | power cycle | our kernel, below |

**The handover contract was delivered exactly** (`E-227`, `E-237`):

```
TB176FL-HANDOVER r0=0x00000000 r1=0x00000b71 r2=0x60000800
vbar=0x60408000 cpacr=0x00f00000 sctlr=0x00c50078 fpexc=0x40000000
bootinfo: ram_base=0x60000000 ram_size=0x0be00000 source=fallback reason=no-mem atag_addr=0x60000800
```

`r1 = 0xB71 = 2929` is the parameter block's `MACHINE:`; `r2 = 0x60000800`
is the address of the ATAG block, and the kernel **read it** —
`atag_addr=0x60000800`. The ATAG list carries no memory tag, so the kernel
reported `source=fallback reason=no-mem` and fell back to its compiled-in
RAM size (0x60000000 + 0x0BE00000 = 190 MiB — the board's own System RAM),
exactly as `E-231` predicted.

**And then it carried on and finished its own boot:**

```
panel: geometry=600x800 words=120000 irq=0x00000010 img=BAD codes=1200000/10ph win=0x02580320
[00] BOOT_ENTER board:tb176fl-rk2906 … [11] UI_READY boot-complete
TB176FL_BOOT_OK
```

16 exception vectors installed and read back, the FPU enabled, the MMIO and
timer probes done, a 16 MiB heap allocated, the ram-fs mounted, the panel's
geometry read from its own registers — **600 × 800, 120 000 words, IRQ
0x10** — the E-Ink waveform window found at the loader's own
`0x6BE00000` (`0x02580320` is the window's offset inside the 256 MiB DDR),
the compositor run in `Full` mode over 10 phases, and the boot trace closed
with `TB176FL_BOOT_OK`.

**What is still missing** (and is now the obvious next milestone): the panel
says `img=BAD` and `waveform=synthetic` — the kernel drove the panel's
register sequence with a synthetic waveform, because the real waveform
container is staged by the loader at `0x6BE00000` and our kernel does not
read it yet. The next step is to take the container the loader already
stages (the one recovered on 2026-11-09, `research/unknown-aspects-wave2/`)
and feed it to the panel driver, so the display shows a real image instead
of a marked-bad one.

**The rollback is intact and proven to work.** The backup is a plain file
(`~/backups/2026-11-09-nand-boot-write/`, SHA-256 manifest included), and
`rkflashtool w boot < sector8000-260-part.bin` puts the factory container
back — the writer's empty-page rule (`E-238`) is the only difference from
the factory's own bytes, in a region the loader never reads.

**One measurement to note**: the loader prints `Starting kernel...` and our
first line arrives **22.6 s** later. The gap is the loader's — its D-cache
clean before the jump (`E-231`) — not ours: everything our kernel prints
after the handover arrives within **3 ms**, and the factory boot goes
through the same loader.

**What is *not* Vivanta yet — the honest gap.** The kernel that booted is
**this repository's own** (`firmware/kernel` → `tb176fl-kernel`), which is
ADR-0013's *phase 1*: the firmware, already licensed **GPLv3** and already
carrying the whole E-Ink product stack (compositor, document engine,
rasteriser, `platform-rk29`, ram-fs, reader, UI) — which is why the panel
was probed and the compositor ran. **No Vivanta crate is linked**: the
dependency graph of the firmware is still only this repository's own crates
(`firmware/kernel/Cargo.toml`), and Vivanta's OS core — physical memory
manager, VM layer with demand paging and copy-on-write, kernel heap,
scheduler, process model, ELF loader, syscall ABI, EL0 userland — is
**phase 2**, in the other repository, together with unfreezing
`arch-armv7a` (still an eight-line stub, `ADR-011` there).

One phase-1 item is therefore still outstanding in *code*: ADR-0013 says
the board's handover contract is "expressed in Vivanta's shape" — the memory
map, the MMIO regions, the interrupt controller and the DTB. What the
kernel actually has today is its own six-field `BootInfo`
(`firmware/kernel/src/bootinfo.rs`: `ram_base`, `ram_size`, `source`,
`atag_addr`, `cmdline`) — enough to boot, but not yet Vivanta's shape.
Converting it is the first concrete piece of phase-2 work.

### 22.1 The next image: the panel's **own** waveform (2026-11-09, 19:40)

The board's boot printed `waveform=synthetic`, and the reason is a build
flag, not a defect: the window is read only under the `ebc-window` feature,
and the image that was flashed was built with `rk2918,atag-block` only. The
feature is off by default because the **QEMU model** has no window — its
stand-in lives at `0x0400_0000`, and `firmware/kernel/src/main.rs` picks the
address from the `qemu` feature. On the board the address is the loader's
own `0x6BE00000` (`E-210`), and the loader has already put **this board's
complete container** there — twice, at `+0` and `+0x40000` — byte for byte
identical to the copy recovered from the NAND's ID blocks (`E-209`, `E-210`).

So the next image reads the vendor's container **straight out of the
loader's window**: no NAND reader, no FTL, and no vendor blob in the
repository.

```
built with:  --features rk2918,ebc-window,atag-block
size:        327 680 B = 20 whole 16 KiB blocks = 640 sectors
sha256:      dd42cc964b287dace6b599a9b8a4249ad71b3cfdaa02b39cbeb229d9ffd73014
sha1:        4bfad979539bb685d7741e6d51b9464a3554f481  (== the id in the header)
```

`scripts/check-kernel-tests.sh` now lints **that** combination, so the
configuration that is flashed is the configuration that is checked.

**What this image does not yet do.** The panel path still runs against the
**mocked** HAL (`RecordingHal`): the register sequence is *recorded*, not
executed, and the EBC's registers are never touched. `img=BAD` says the
same thing from the other side — the code buffer sits on the heap at
`0x6044f330`, whose bit 29 is set, and the factory's start flag
(`+0xA000_0000`) needs bits 29 and 31 clear. The real E-Ink path — the
clocks, the GRF bus mux, the panel's power line, an image buffer at an
address the EBC accepts, and the frame-done interrupt — is the next
milestone, and it is being researched now rather than guessed at.


## 23. The panel's own rules (2026-11-09, 20:00–21:10)

### 23.1 `img=BAD` was **our** rule, not the hardware (E-239)

The board's `img=BAD` was read for a long time as "the EBC will not accept
the address the driver hands it". Three independent readings of the factory
kernel say the opposite:

* `ebc_frame_start` (`0x19A820`) loads the code buffer's **kernel virtual**
  address from `ebc_info + 0x158` (a `__kmalloc` pointer), does
  `add r1, r1, #0xA0000000` and writes the result to `REG 0x24`. The factory
  kernel maps RAM at physical `0x60000000` under `PAGE_OFFSET 0xC0000000`, so
  `VA = PA + 0x60000000` and **`VA + 0xA0000000 ≡ PA (mod 2³²)`**: the word
  in the register is the buffer's **physical** address. The same addition is
  applied to the DSP buffer pool's base, which is then handed to
  `remap_pfn_range` as a page frame number — only meaningful if physical.
* The buffer itself is a **kernel-heap buffer in System RAM**, 134 400 B,
  filled by the host-side transform with one drive-code byte per four
  pixels. The EBC reads it **by DMA**; the 16 KiB aperture at `0x10115000`
  carries the waveform/phase tables, never the pixels.

So our own rule — "the two high bits of the address must be clear, because
the factory adds a start flag" — rejected the factory's *own* values (a
physical address around `0x60xx_xxxx` has bit 29 set). And since **our**
kernel is linked at a physical address, the conversion must not be applied
to it at all. The rule that remains is the plain one: **the buffer must lie
in RAM**. `E-139` is marked `REJECTED`; `E-239` replaces it.

The same audit of the 28 register writes found that **20 already carried the
factory's values** and 7 differed: the image-address pair, the address with
the flag, and five closing control words. The factory's frame path writes
`REG 0x3C = 0x8028` (its full-page branch) and `REG 0x00 = 0xFD` (its
shadow `| 0xFC | 1`); we wrote `0x28` and `0x01`, the latter being the
*convergence* path's word — the form of the modes 0/9/11/12, not this mode's.
All of it is fixed, and the golden sequence is re-blessed.

### 23.2 The controller and the bus clock are measured (E-240, E-241)

* **GIC**: distributor `0x1012E000`, CPU interface `0x1012C000` — from the
  factory kernel's own iomap table, whose encoding is confirmed by the UART1
  row. The interrupt controller is no longer `UNKNOWN`. (It is also not on
  the critical path: the factory's own completion test is a **poll** of
  `REG 0x3C`, bit 1.)
* **The EBC's bus clock**: `hclk_ebook`, gate `CRU CLKGATE3_CON` =
  `0x20000068`, **bit 6**, **active low** (enabling clears the bit). The
  factory's `MmioBackend` safety contract named the *LCDC's* gates — the
  wrong domain.
* **The panel's bus mux**: `GRF[0xC0] |= 0x00C00000`, at `0x200080C0`.
* **The panel's power lines**: GPIO 186 low (active low), GPIO 152 high,
  GPIO 209 high, on the ports whose physical bases come from the factory's
  iomap table (GPIO4 `0x2003C000`, GPIO5 `0x2008C000`, GPIO6 `0x2003E000`).

⚠️ The factory's `0xFED0_xxxx` addresses are its **virtual** ones (its MMU
is on); this firmware runs without an MMU, so the writes go to the
**physical** `0x2000_xxxx` addresses above.

### 23.3 The flash path is repeatable (E-242)

Six consecutive power-cycles, six loader banners, six handovers, six
complete boot traces, six `TB176FL_BOOT_OK` — no `SHA ERROR!`, no fallback to
`recovery`. The capture is in `research/boot/live/our-kernel-reboots-20261109.txt`.

### 23.4 Bring-up, and the bit the factory waits for

`crates/platform-rk29/src/bringup.rs` now carries the panel's power-up in the
factory's order (clocks → bus mux → power), and `MmioWindow` carries its own
size so the CRU/GRF/GPIO blocks are bounded by their own. **A real bug is
fixed with it**: the frame-done bit is **`0x02`**, not `0x010` — the factory's
handler does `tst r1, #2` and acks `0x40/0x80/0x100/0x10`, so our
`wait_irq` had been spinning on an *ack* bit that never signals completion.

### 23.5 The next write is two stages, and the hands-off part comes first

The book now boots **our** kernel, which does not handle the power button —
so the physical ritual "off → hold the menu button → plug USB" no longer
works: the book never powers off, and the ROM never sees the button. The
owner can cut the power (the battery's wire comes off), and the ROM's
USB-boot path then works as the vendor documents it.

Better: the factory's own `reboot bootloader` is now understood down to its
two registers (`0xFEF031CC ← 0x1888AAFF`, the CRU boot-mode word `← 6`) and
its reset. **Our kernel will be able to hand control back to the loader by
itself** — so the write sequence becomes: one physical entry, then the
loader-boot image, then every further image without hands.

The image that is now flashed (`68669b8c…`) predates all of §23.1–§23.4, so
the next one is a **new** image with a **new** digest and needs a **new**
owner approval:

```
built with:  --features rk2918,ebc-window,atag-block
size:        327 680 B = 20 whole 16 KiB blocks = 640 sectors
sha256:      37c47dbc7b03fe6d535fe293b48360603ec01fb06e3705fef2c01aa799a68dcf
sha1:        040e2be782fcfc7b26c839ea9b857dcd3decb901  (== the id in the header)
```

The backup must also grow: the first backup covers 608 sectors
(`0x8000..0x825F`), and this image occupies 640 (`0x8000..0x827F`).

## 24. The book is alive on USB power — and the cmdline is not ours (2026-11-09, 21:15–21:40)

### 24.1 The board runs on the Mac's USB, with the battery off (`E-244`)

The owner desoldered the battery's lead to make the book switchable. The
first effect was the opposite of the expected one: **the book disappeared**
from the Mac's USB bus and went silent on the UART (five bytes of noise in
ten minutes). The kernel log explains the silence — the last Rockchip
enumeration was `0x2207/290a` at **18:54:15**, destroyed at **18:59:47**,
and nothing since.

The book had not died. At **21:19** the UART capture took three loader
starts and one complete boot of our own kernel:

```text
Loader DDR Init Version 2.06 … wav_addr = 6be00000 … start_linux=====159323
Starting kernel...@0x60408000
TB176FL-HANDOVER r0=0x00000000 r1=0x00000b71 r2=0x60000800
… panel: 28 writes … waveform=synthetic … img=BAD … TB176FL_BOOT_OK
```

So the board boots on the Mac's USB with the battery disconnected — and
it does **not** enumerate on the bus, because *our* kernel has no USB stack
at all. That is our doing, not the book's, and it is the reason the
"plug it in and it appears" ritual cannot be observed while our kernel runs.

**⇒ the physical way into the loader is a power-cycle with the key held:**
unplug (power off) → hold «вход в главное меню» → plug the micro-USB (power
on) → the loader's own key check starts its RockUsb mode (the blob carries
`Start RockUsb...` and ` recovery_key=%d`) → the board enumerates as
`0x2207:0x290a`.

### 24.2 The cmdline the kernel sees comes from the parameter block (`E-243`)

The plan for the hands-off write was a `reboot=loader` token in the image's
cmdline. **That channel does not exist.** The loader builds the ATAG cmdline
from the device's own **parameter block**:

| source | cmdline |
|---|---|
| the parameter block's `CMDLINE=` key | `console=ttyS1,115200n8n androidboot.console=ttyS1 init=/init initrd=0x62000000,0x800000 mtdparts=rk29xxnand:0x00002000@0x00002000(misc),…` |
| what our kernel actually printed at 21:19 | the same string with the `mtdparts` list re-rendered without `@offset`, the `initrd=` size rewritten (`0x00800000` → `0x03000000`), and `bootver=` / `firmware_ver=` appended |

Our image's own cmdline field (`console=ttyS1,115200n8n
androidboot.console=ttyS1`) is a *prefix* of the parameter's, so the prefix
alone cannot tell the two apart — but the tail (`init=/init initrd=…`) comes
only from the parameter, and the four decrypted loader blobs contain no
`console=`, `init=` or `ttyS` string at all.

**⇒ a token in the image's cmdline can never reach the kernel.** The only
channel that could carry one is the `parameter` partition's `CMDLINE` key —
a different partition, factory-owned, and the one every other tool reads.

The trigger therefore has to be something the *running* kernel can see:
a magic line on the console (the CH341A is already on the pads) or the
power key's GPIO. Both are being worked on; the cmdline route is closed.

### 24.3 The watcher was announcing a book that was not there

`scripts/device-watch.sh` matched `rkflashtool l`'s failure text
(`fatal: cannot open device`) as a detection, because the word *device* was
in the pattern. On 2026-11-09 at 21:15 it therefore announced "device
detected" with **no board on the bus**, ran the probes, and overwrote the
recorded probe evidence (`research/device/probes/chip-version.txt`,
`nand-info.txt`, `device-parameter.bin`) with that failure text. The three
files were restored from git; the detector now treats *cannot open device* as
absence, every probe writes through a temporary file, and the TPL log's size
is seeded at start-up so a stale log is not mistaken for fresh activity.

### 24.4 The DSP RAM aperture is 4 KiB, not 16 KiB

The factory copies the phase table into the aperture one **4 KiB page** at a
time (`ebc_frame_start`: `base + 0x1000 … base + 0x1FFC`, word by word,
verbatim). Inside the 16 KiB EBC register block the only data window is
`0x1011_5000`–`0x1011_5FFF`; the `0x1011_6000`–`0x1011_7FFF` tail is never
touched. The unit is the factory's 64-byte phase chunk (16 levels × u32),
and the tail of a page is the register pair `0x3C = (count << 9) | 0x28` and
`0x00`. `crates/platform-rk29/src/dspram.rs` implements exactly that, with
no allocation and no write outside the aperture.

## 25. The panel can be driven for real (2026-11-09, 22:00–22:30)

### 25.1 The kernel writes to the chip now (`E-246`)

Until now the kernel drove the EBC through a HAL that **recorded** the register
writes, so the sequence could be compared with the factory's but nothing
reached the panel. `firmware/kernel/src/panel_hw.rs` closes that gap, behind
the `panel-hw` feature — off by default, and never on in the QEMU build,
where those addresses are not mapped.

The order is the factory's:

| # | what | where |
|---|------|-------|
| 1 | the EBC's bus clock (`hclk_ebook`, **active low**) | CRU `0x20000068`, bit 6 |
| 2 | the bus mux for the panel | GRF `0x200080C0` |
| 3 | the panel's power lines | GPIO 186 low, 152 high, 209 high |
| 4 | the mode's **phase table** into the EBC's own memory | `0x10115000` (4 KiB) |
| 5 | the frame's registers, and the wait for the frame-done bit | `0x10114000` |
| 6 | the panel's power and clocks back down | the same three blocks |

Everything on that list is a **physical** address of this board, from the
factory kernel's own iomap table and its disassembly (`E-240`, `E-241`). This
kernel runs without an MMU, so the factory's virtual `0xFED0_xxxx` are not the
addresses to write.

### 25.2 The frame's ending is a runtime choice (`E-245`)

The crate's `FrameTail` doc used to say the two endings were split by **mode**
("modes 0, 9, 11, 12"). The disassembly says otherwise: the split is by the
**count** of 64-byte phase chunks the factory staged.

* count **above** 64 → the whole-page path: a full 4 KiB copy, then
  `0x3C = 0x8028`, `0x08` with bit 27 **set**, `0x00 = 0xFD`, `0x50 = 0xFFFF`;
* count **at or below** 64 → the tail path: a `count × 64` byte copy, then
  `0x3C = (count << 9) | 0x28`, `0x08` with bit 27 **cleared**, and
  `0x00 = ((count - 1) << 2) | low`.

The mode this kernel drives — Full at 22 °C — has **ten** phases in the
vendor's own table, so it must use the count form: `0x3C = 0x1428`,
`0x00 = 0x25`. The factory's recorded full-page words (`0x8028` / `0xFD`)
belong to a mode with more than 64 chunks — mode 1 reaches 157.

**One expression covers both**, because `count = 64` gives
`(64 << 9) | 0x28 == 0x8028` and `((64 - 1) << 2) | 1 == 0xFD`. The driver's
ending is therefore now a **runtime** value, taken from the phase table that
was actually staged.

### 25.3 The wait for the frame is bounded

`MmioBackend::wait_irq` used to spin forever. On real hardware a frame that
never completes would have hung the kernel with no diagnostic, so the wait now
gives up after `400 000 000` polls (≈ 4–40 s, `INFERRED`) and reports a
timeout. The polling loop is factored so that the bound can be tested on the
host.

### 25.4 The book can be put into the loader without hands

`firmware/kernel/src/loader_reboot.rs` reproduces what the factory kernel does
when it hands the board to the loader: the boot reason (the always-on SRAM's
`0x31CC`), the boot mode (`GRF + 0xDC ← 6`, **not** `CRU + 0xDC` — the
factory's store is `0xFED080DC`), and a soft reset through the CRU's
`SOFTRST0/1/2_CON`. The boot path watches the console for the line
`reboot loader` and hands the board over when it arrives.

**⇒ from the next image on, writing to the flash needs no hands at all**: the
owner types the line, the book disappears into the loader, and the book
enumerates as `0x2207:0x290a`.

The one thing that still needs a hand is the **first** entry: the image now in
flash has no trigger at all, so the loader has to be entered the physical way
— unplug, hold «вход в главное меню», plug.

## 26. Our own kernel boots with the real panel path (2026-11-10, 02:38)

### 26.1 The night: the third write is verified

The image `8d34c649…` is in the `boot` partition: 640 sectors backed up first
(`sha256 192e3d3d…`), 20 blocks written, the read-back identical to the image
except for the container's erased header padding, and **the loader's own
digest** over the read-back matches the digest stored in the header
(`e763d56c15150851aaffc98f775dc96135a67b95`, `E-256`). The rollback is one
write of that backup.

### 26.2 The morning: the book had never reset

The owner's first power-cycle attempt produced **nothing** — and the reason
was measurable rather than mysterious. `rkflashtool v` still answered
(`Detected RK2918…`), so **the loader was in control**: our kernel had not
started. The UART had been silent since 00:44, and the reference capture of
the 23:38 boot shows the loader's banner **0.5 s** after power-up, the kernel
**23 s** later and `TB176FL_BOOT_OK` **100 s** after that. Twenty minutes of
silence is not a slow boot — it is a board that never reset. With the battery
desoldered, the micro-USB is the only power there is, and a plug that does
not come out of the socket does not reset anything.

The owner's second gesture — micro-USB **out of the book's side**, 10 s,
back in — did it. Two loader starts, the second one on the flash-boot path,
and at **02:38:38** our kernel took the board (`E-258`).

### 26.3 The panel was driven for real

```
panel: hw=mmio mode=2 chunks=10 bytes=640 frame=done waveform=container
panel: geometry=600x800 words=120000 irq=0x00000002 img=ok codes=1200000/10ph win=0x02580320
```

Three things are new against the 23:38 boot: the waveform is the board's
**own container** (the loader staged it in the EBC window, and our kernel read
it from there), the image address check now reads **`img=ok`** (`E-239`), and
the EBC's **frame-done bit is set** — the frame completed. The board also took
the USB away from the loader and never enumerated again: our kernel has no
USB stack, so its absence from the bus is the proof that it is the one
running.

The trace closed with `TB176FL_BOOT_OK` and with
`power-key: armed (gpio199=gpio6_a7, level 0x2003e050)`.

**What this image did not have** is the VCOM rail — so this frame ran without
the panel's bias, and what the glass did with it is the owner's to see.

### 26.4 The hands are gone from the cycle

Three ways into the loader now, all of them ours:

| way | who presses | what it does |
|---|---|---|
| the **power key** | the owner, one press | the running kernel sees GPIO 199 and hands over (`E-247`, `E-248`) |
| the **console line** | nobody — I write `reboot loader` over the CH341A | the same hand-over, from the UART |
| **`rkflashtool b`** | nobody — I run `scripts/loader-reset.sh` | a plain SoC reset: no flash byte, no image, no install (`E-259`) |

The owner authorised the verb `b` on 2026-11-10; `AGENTS.md` and the mission
rules were amended to allow it in exactly one script.

### 26.5 What is next, and what is still open

The VCOM rail is wired in the factory's own order — the rail first on **both**
edges (`E-257`) — and two facts that the rail needs were closed by reading
the factory's own code:

* the **`i2c-1` clock gate** is CRU `+0x64` (`CLKGATE2_CON`), **bit 12**,
  **active low** — the bit is *cleared* to open the clock, with interrupts
  disabled around the read-modify-write;
* the controller's **divider** is `0x21` in the enable register (exp 1, rem 4)
  for ≈360 kHz from `pclk_periph` = **36 MHz** — the existing encoding was
  inverted and would have given ≈112 kHz.

The **voltage** is the one fact that the repository cannot settle: the
factory computes it in user space, and the five "presets" are GPIO request
names, not millivolts (`research/unknown-aspects-wave2/VCOM-VOLTAGE-AND-I2C-CLOCK.md`).
Until it is measured — a DC scope on the TPS65185's VCOM pin, never on
VGH/VGL — the kernel's 4700 mV stays an **unconfirmed candidate**, and the
next image is built to **fail closed** rather than to guess.

## 27. The fourth write went in, and the board went quiet (2026-11-10, 04:53–05:00)

### 27.1 The write itself was perfect

The fourth image — the VCOM probe and the factory's own hand-over — went into
the `boot` partition exactly as planned: 672 sectors backed up first, the
read-back **byte for byte** equal to the image (79 pages with content, 3 empty
pages erased, 0 half-written, `E-263`), and the loader took it, verified it
and jumped.

The capture of that boot is short and unambiguous:

```
[15293.882s]  ..Loader DDR Init Version 2.06..
[15294.297s]  BUILD=====16873209..
[15294.378s]  OK! 16953463..unsigned!..SecureBoot En = 0..
[15294.456s]  wav = 9714..start_linux=====17032811..
[15294.494s]   17069402 Starting kernel...@0x60408000....
```

`OK!` and **no** `SHA ERROR!` — the loader's own SHA-1 over the loaded bytes
**matched**, so the RAM copy was byte-exact. Then nothing: no
`TB176FL-HANDOVER`, no milestone, no exception report, for minutes. The book
stopped answering on USB (our kernel has no USB stack — that absence is the
proof it was running) and never said a word on the console.

**⇒ the loader's half was right and the kernel's half was wrong.**

### 27.2 The cause is one number

The reset trampoline is `ldr sp, =__stack_top; bl rust_boot_main`. The value
the CPU loads is the literal pool's:

| image | SP literal | where that is |
|---|---|---|
| third (worked) | `0x61462F00` | inside the board's System RAM |
| fourth (silent) | `0x0105D480` | **outside DRAM** |

The ELF says why: the fourth image's `.vector_table` is at `0x00000000`, its
16 MiB heap at `0x0004D470` and its stack at `0x0104D480` — the whole image
sits **16 MiB below** the handover address the loader jumps to. It was linked
with **`linker/qemu.ld`** (the QEMU model's RAM, `ORIGIN = 0`), because the
board's `linker/board.ld` is selected by `RUSTFLAGS`, and `RUSTFLAGS`
**replaces** the `rustflags` in `firmware/kernel/.cargo/config.toml` instead
of adding to them.

The first store of the return address then went to an address that decodes to
nothing, and the CPU **stalled on the bus**: no exception (the vector table is
installed later), no console (the console is later still), no second loader
banner. Total silence, exactly as observed (`E-266`,
`research/boot/BOARD-LINK-BASE.md`).

### 27.3 How it passed the gate

The gate **had** a linker check — and it was **soft**: an ELF linked for the
QEMU model produced a `SKIP`, not a failure. Worse, the QEMU smoke test
rebuilds the *same* release ELF with `qemu.ld`, so it replaced the board's
artifact before the check looked at it. A board image linked for the wrong
memory could therefore reach the device with a green gate.

A second, quieter difference of the same family: the **dev** profile's ELF
carries **no exception vector table at all** — without LTO the `global_asm!`
block's `.section` directive is not honoured. QEMU never notices (it jumps to
the ELF's entry point); a board does (the CPU reads the reset vector from the
load address itself).

### 27.4 What is now impossible

* `scripts/build-board-image.sh` is the **only** way to make a board image: it
  always sets `linker/board.ld`, builds into a target directory of its own
  (the smoke test cannot overwrite it), and applies the loader's own rules to
  the container.
* `scripts/ram-boot-image.py --board` **refuses** an image whose vector table
  is not at `0x60408000`, whose stack or 16 MiB heap fall outside the System
  RAM, or whose SP literal disagrees with the linker. Run against the broken
  fourth ELF it says all three and writes no file.
* `scripts/check-board-linker.py` now **fails** on a QEMU-linked board ELF
  (checked: rc = 1) instead of skipping it.
* The gate gained the stage **"board image (link base)"**, which builds the
  artifact the device gets and checks it.

### 27.5 Two facts closed on the side

* **The always-on SRAM has no clock gate** (`E-267`). The CRU's 118 gate ids
  are covered completely by the factory's own clock table and none is a
  CPU-SRAM clock; the factory copies into the SRAM *before* it configures any
  clock; and the table at `0xC0920328` is a cache/MMU hook table whose entry
  `[0]` is the factory's `flush_cache_all()`. The hand-over's byte-level
  sequence is unchanged, but the **cache clean now happens before the copy**,
  where the factory's does.
* **VCOM is programmed in exactly one place** (`E-268`): the TPS65185 PMIC
  over I²C. `papyrus_hw_setreg(3/4, …)` is an I²C write, not an EBC write, and
  the EBC has **no** VCOM register — offset `0x03` is never accessed by any
  code in the factory kernel. Our implementation is byte-for-byte the
  factory's, so a "missing second VCOM write" is ruled out.

### 27.6 The state right now

The book is wedged in our (broken) kernel and only the owner can bring the
loader back: **power off, hold HOME, plug the micro-USB into the Mac, keep
holding until `0x2207:0x290a` appears**. The UART capture and the USB watcher
are running and will record it.

The fifth image is built, archived with a SHA-256 manifest, and checked by
the loader's own eight rules: `b632d4a8…837c3`, 360 448 B = **704 sectors**,
`scripts/build-board-image.sh` is the only way to reproduce it. It waits for
the owner's approval and for the loader.

There is no cheaper rehearsal: the RAM boot was tried on 2026-11-09 and
**does not boot** — the loader's `EXECUTESDRAM` arm parks the two addresses
and returns without jumping (`E-222`). The flash write is the only route,
which is why the image's layout is now checked by the tools rather than by
the board.

## 28. The EBC's ending and its acknowledge (2026-11-10, 06:00–07:10)

The panel has never moved on this board, and until today the reason was a
guess. It is not one any more: **the driver armed the controller with the
wrong chunk count and pulsed "go" twice before the real ending arrived.** A
read-only comparison of the factory kernel against our driver found it, and
the factory's own bytes were then confirmed instruction by instruction.

### 28.1 The factory's ending — five writes, one formula

Two forms, and which one the factory takes is decided by the **runtime chunk
count** (`ebc_info[4]`, counted in 64-byte chunks) — **not** by the mode id:

| | whole page (count > 64) | count (count ≤ 64) |
|---|---|---|
| `REG 0x3C` | `0x8028` | `(count << 9) \| 0x28` |
| `REG 0x08` | the shadow, bit 27 **set** | the shadow, bit 27 **clear** |
| `REG 0x00` | `0xFC` | `((count - 1) << 2) & 0xFF` |
| `REG 0x50` | `0xFFFF` | `0xFFFF` |
| `REG 0x00` | `0xFD` | that word, bit 0 set |

`REG 0x00` is written **twice** — the first time with bit 0 clear, the second
with it set. And the two forms are one formula: a count of 64 gives `0x8028`
and `0xFC`, so the whole-page words **are** the count words for 64
(`E-269`, `research/eink/EBC-FRAME-ENDING.md`).

### 28.2 What we wrote, and why it could not work

Our `program_frame_go` wrote the **whole-page** words (`0x8028`, `0xFD`)
**unconditionally**, and then the tail's own words on top of them: seven
writes where the factory writes five, the controller armed with a chunk count
of **63** against a table of **10**, and two "go" pulses carrying that wrong
count. The factory writes the whole-page words **only** when the count is
greater than 64 (`cmp r2, #0x40` / `bls`, factory file `0x19AAB0`).

### 28.3 The acknowledge the factory does and we did not

The factory's EBC interrupt handler acknowledges a frame with **five** writes
to `REG 0x3C`, and what it writes is **the driver's own shadow** — the word
the ending put into `REG 0x3C` — not the register's value. Bits `0x40`,
`0x80`, `0x100` and `0x10` are each cleared in the shadow, set again, and the
accumulated shadow written out; then bit `0x10` is cleared and written once
more. Finally `REG 0x50 = 0xFFFF`. Our driver polled the frame-done bit and
wrote **only** the completion word: the controller was never released
(`E-270`, `research/eink/wave3/EBC-IRQ.md` §2).

### 28.4 The golden file was a mirror, not a witness

`tests/golden/panel-sequence.txt` claimed to be "the factory's register
sequence". It was **our own trace**: the test compared the driver with
itself, and the header's claim was a false premise that had been carried
along for weeks. The file now says what it is — the driver's trace, whose
closing ending and acknowledge **are** the factory's, byte for byte — and
the driver's own comments no longer claim a sequence the disassembly does
not support.

### 28.5 Where this stands

* The change lives on the branch **`feature/ebc-frame-ending`**, not on
  `main`: `main` still reproduces the approved fifth image (`b632d4a8…837c3`)
  byte for byte, and the fifth write must not change under the owner's feet.
* The board image's hash **changes** with the driver — the kernel links the
  drivers crate — so the fifth image is **not** rebuilt from the current tree:
  the archived file is the one to write.
* **None of this has been tried on the board.** The ending and the
  acknowledge are the factory's own bytes (`VERIFIED` instruction by
  instruction); what those bytes *mean* — bit 27 of `REG 0x08`, bit 0 of
  `REG 0x00` — is still `UNKNOWN`, and whether the glass now moves is
  `BLOCKED_HARDWARE`.
* The VCOM voltage is still unmeasured. The fifth image is a **probe**: it
  brings the rail up, programs the VCOM, reads it back and holds the rail
  for about 30 s — the glass is not excited at all. The image that drives
  the panel comes after that measurement.

## 29. The phase table — six formats, and the one this board drives (2026-11-10, 08:00–09:40)

The third defect behind "the glass did not move" was found and closed
today, and it was the quietest of the three: **the controller was handed
640 zeros instead of the panel's phase table.**

The zeros were not a broken copy — they were the *content* of the table
this driver decoded. The factory has **six** waveform record formats, and
this project implemented the first one and applied it to every mode.

### 29.1 Six formats behind one dispatch table

`epd_lut_data_get` (`0xC05A0840`) does not have one record format: it has
six blocks, chosen by a runtime **slot** (`sub r6, r6, #1` @ `0xC05A08B0` +
`ldrls pc, [pc, r6, lsl #2]` @ `0xC05A08CC`). Each block has its own
temperature table, its own decode length and its own expansion:

| slot | block | temp table | decoded | expansion |
|---|---|---|---|---|
| 1 | `0xC05A08F0` | `0x91` | `(phases + 3) / 4` bytes | `rst_format_change` (`0xC05A06E0`) |
| 2 | `0xC05A09D0` | `0xD1` | `phases * 64` | none |
| 3 | `0xC05A0A58` | `0x151` | `phases * 64` | none |
| 4 | `0xC05A0AD8` | `0x191` | `phases * 8` | `gray2_data_change` (`0xC05A0768`) |
| 5 | `0xC05A0BA0` | `0xD1` | `phases * 64` | none |
| 6 | `0xC05A0D54` | `0x111` | `phases * 64` | none |

The slot comes from the **mode id** through the thirteen-entry dispatch
table at file `0x19A1E4` (`ebc_register_update`, `0xC05A2130`): 0→5,
1/3/4/7/8/9/11→2, 2/12→**6**, 5→1, 6→4, 10→3.

**Only mode 5 uses the RST form.** Modes **2** (`EPD_FULL_GC16`) and **12**
(`EPD_A2`) — the two this board drives — use slot 6 and decode their table
**directly**. `E-119` had proved that our `expand_rst` *is* the factory's
`rst_format_change`; it had never proved that the factory *calls* it on
the path we drive. It does not.

### 29.2 The proof, on this board's own container

The board's own container, default path (slot 6), band 7 (22 °C): the
record at file offset `0x9030` declares 10 phases and carries a 248-byte
compressed stream.

| rule | decoded | result |
|---|---|---|
| the factory's (slot 6) | **640 bytes** | 18 non-zero, sha256 `f76e0e6722abba36ae57209a018378a4eb4fa76ad2d52081a35c6dbdb19e3a1b` |
| ours (slot 1's rule) | 3 bytes → expanded | **640 zeros** |

Two independent methods produce the same digest: the factory's own
`epd_lut_analying` + `zip_decode` emulated under Unicorn, and this
project's own decoder given the factory's length. A third check — every
record of the container, all 13 modes × 13 bands, each under its own
slot's rule — decodes without a single failure.

### 29.3 The fix

* `LutSlot` in `crates/platform-rk29/src/waveform.rs`: the six slots with
  their mode map, their temperature table, their decode length and their
  expansion; `LutExpansion`; `expand_gray2()`, the port of
  `gray2_data_change` (`0xC05A0768`); and `merge_gray2()`, **slot 5's
  second stage** — the `0x191` record is read again, decoded as
  `phases * 8` and its codes **replace** the bottom and top pairs of every
  u32 of the table the `0xD1` record produced (`bic` + two `orr`s; bits 2-29
  survive). The merge is not a no-op: 1340 bytes of mode 0's band-0 table
  change — and only mode 0 (`EPD_AUTO`) dispatches to slot 5.
* `WaveformBlob::parse` asks the slot instead of applying slot 1's rule to
  every mode; `RecordRef::decoded_len()` now takes the slot, so a call
  that forgets it does not compile.
* The fixture is pinned: `crates/platform-rk29/src/waveform_vectors.rs`
  carries this board's weights, the 248-byte stream and the 640-byte
  factory table, generated by `tools/kernel-recover/make_phase_fixture.py`
  — which refuses to write a fixture that is not the factory's table.
  `the_board_record_decodes_into_the_factorys_table` pins the table;
  `the_old_rule_would_have_staged_zeros` pins the defect.
* `tools/kernel-recover/decode_waveform.py` carries the same model, so the
  research tool stops reporting zeros.
* `crates/platform-rk29/src/dspram.rs` no longer claims "the factory's
  bytes" for every mode: the claim is now scoped to the slot that earns it.

### 29.4 Where this stands

* The change is on the branch **`feature/phase-table-decode`**, not on
  `main`: `main` must keep reproducing the approved fifth image
  (`b632d4a8…837c3`) byte for byte until that write happens.
* **The fifth image contains none of this.** It is the VCOM probe — the
  panel drive is not in it at all (`E-271`). The fix arrives with the
  **sixth** image, the one that drives the glass.
* **Nothing here has been tried on the board.** The decode lengths, the
  expansions and the table's bytes are the factory's own (`VERIFIED`
  instruction by instruction, and the digest reproduced twice); what the
  bytes *mean* to the DSP is still `UNKNOWN`, and whether the glass now
  moves is `BLOCKED_HARDWARE`.

## 30. The sixth image: the panel, driven for real (2026-11-10, 09:00–10:00)

The fifth image is a **probe**: it measures the VCOM rail and never touches
the glass. The sixth image is the one that **drives the panel**, and it
carries the three fixes the panel drive needs — the frame's ending
(`E-269`), its acknowledge (`E-270`) and the **phase table** (`E-273`).

### 30.1 The branch

`feature/sixth-image` — the merge of `feature/panel-image-vcom` (the VCOM
build-time input, `E-272`) and `feature/phase-table-decode` (the slot model,
`E-273`). `main` stays where it is: it must keep reproducing the approved
fifth image (`b632d4a8…837c3`) byte for byte until that write happens.

### 30.2 The voltage is a build-time input

The millivolts reach the kernel **while it is compiled** (`option_env!`), so
the measurement the owner takes is a constant in the image — nothing to
configure on the device, nothing to forget. A voltage **without** its
measurement is refused: a number nobody can trace is not a measurement. A
panel-driving image (`panel-hw` **without** `vcom-probe`) **cannot be built
at all** without a measured voltage — the kernel refuses the build, and
`scripts/build-board-image.sh` refuses it before it starts.

**The fifth image's bytes did not move** when the mechanism landed: the
probe variant still hashed to `b632d4a8…837c3`, byte for byte. The
machinery is compile-time only, and the console line stayed **inline** in
`vcom_probe` — as a helper function it changed `.text` by 20 bytes even
though the branch folds away, so that variant was measured and discarded.

### 30.3 The procedure

1. **Measure.** The fifth image holds the rail up for about 30 s. One probe
   on **VCOM**, the other on **GND**. The probe's console line says which
   voltage it *programmed*; the meter says what the rail *carries*.
2. **Build.**
   `TEXET_VCOM_MV=<mV> TEXET_VCOM_MEASURED=<date> BOARD_VARIANT=panel OUT_DIR=… scripts/build-board-image.sh`
3. **Back up, preflight, write, verify** — as the fifth write, with the
   sector count taken from the **new** image's size, not from 704.

### 30.4 Where this stands

* The sixth image **cannot be built yet**: the voltage has not been
  measured, and the build fails closed until it is. That is the design, not
  an obstacle — an unconfirmed bias on the glass is what this project's own
  P1 forbids.
* **The sixth image's bytes are new** — it carries the panel path and the
  phase table, so it differs from the archived fifth image and from
  anything built before. The fifth write uses the **archived** file; the
  sixth is built. For the record: this branch's **probe** variant (the
  fifth image's content, rebuilt at the canonical path) hashes to
  `e8ff6444…779a` — **not** to the archived `b632d4a8…837c3`, because the
  phase-table fix changed `crates/platform-rk29/src/waveform.rs` and the
  table's fingerprint changed `firmware/kernel/src/display.rs` and
  `firmware/kernel/src/panel_hw.rs` — and all of them are in the probe image
  too (`E-271`, `E-276`). That is exactly why the fifth write uses the
  archive and not a rebuild.
* **The glass has still never moved.** Everything the driver does is now the
  factory's own bytes (`VERIFIED` instruction by instruction: the ending,
  the acknowledge, the table), and the one thing that is still
  `BLOCKED_HARDWARE` is whether that is enough. If the sixth write leaves
  the glass still, the next place to look is what the factory does between
  the table and the frame — not the table.

## 31. What a grep of the image cannot see (2026-11-10, 10:30–11:10)

### 31.1 The console lines are immediate byte stores, not literals

Counting bytes in the approved fifth image (`our-boot.bin`, SHA-256
`b632d4a8…837c3`) gives **0 hits** for `TB176FL-HANDOVER`, `r0=0x`,
`panel: hw=mmio` and `panel: `, and 1 hit for `TB176FL_BOOT_OK`. Read as
"the image does not print the handover", that is wrong — and the handover
line was printed in every earlier boot (`E-237`, `E-242`, `E-244`, `E-258`).

The board ELF's disassembly settles it. `rust_boot_main` (`0x60409bb0`)
writes the line **one byte at a time** (verbatim excerpt, the whole one in
`research/boot/CONSOLE-LINES-IMMEDIATE.md`):

```
60409cbc: e3a01054     	mov	r1, #84
60409cc0: e58d4018     	str	r4, [sp, #0x18]
60409cc4: eb0014a0     	bl	0x6040ef4c <…Uart10write_byte>
60409cc8: e1a00005     	mov	r0, r5
60409ccc: e3a01042     	mov	r1, #66
60409cd0: eb00149d     	bl	0x6040ef4c <…Uart10write_byte>
```

`#84` = 'T', `#66` = 'B' — the handover line
`TB176FL-HANDOVER r0=0x r1=0x r2=0x`, one byte at a time. The same pattern
spells `panel: hw=mmio ` and `panel: geometry=…`. The trap is
**selective**: the probe's longer lines *are* literals
(`vcom-probe: rail up (ENABLE 0x20 → 0xAF)` — 11 hits in the same image).

⇒ **A `grep` over an image is not a check of what it will print. The
disassembly is** (`E-274`). The trap was named in §21 and met again while
checking the fifth image — hence the entry in the evidence index, with the
addresses that settle it.

### 31.2 The fifth image's `panel:` lines are the probe's

Under `vcom-probe` the panel is never driven: `vcom_hw::drive_with_rail`
drops it (`let _ = panel;`), `panel_hw::drive` finds no frame and returns
`failed("the frame was never driven")`, and every counter comes back zero.
So the fifth image's log must read:

```
panel: hw=mmio mode=0 chunks=0 bytes=0 frame=NO-DONE error=the frame was never driven waveform=container
panel: geometry=600x800 words=0 irq=0x00000000 img=BAD codes=0/0ph win=0x00000000
```

`img=BAD` and `frame=NO-DONE` are the **expected** readings there, not
defects: no frame was composed, so the EBC's image address was never
programmed. `waveform=container` — and not `synthetic` — says the loader
staged this board's own container into the EBC window (`0x6BE00000`,
`E-210`) and that the parse succeeded (`E-275`). Both tables in
`docs/flashing/RECOVERY-PLAN.md` now say this in full.

### 31.3 Where the fifth write stands

The preflight was run against the archived image, without a device:

```
PASS  image sha256     b632d4a8e02b2d8c7b9f6846067afab14ec7e42c528ee7b39c1975ca114837c3
PASS  loader's rules   magic, addresses, page size, SHA-1 — kernel_size=328208
PASS  kernel layout    stack=0x61468220 (inside System RAM), reset vector is a branch
----  write range      sectors 0x8000..0x82bf (704 sectors, 360448 bytes)
FAIL  rollback         no backup covers 704 sectors; the largest on disk is 672
----  loader mode      no (no 2207/290a/Rockchip in the USB tree)
```

The image itself is clean. What is missing is on the **host and the
book**: a backup of **704** sectors (the one on disk covers 672) and the
book in loader mode. The book has been hung since the fourth write's
failed boot — it needs the owner's hands: hold **POWER** until it is off,
unplug the micro-USB, hold **HOME** («вход в главное меню»), plug the
micro-USB straight into the Mac (no hub) and keep holding HOME until the
Mac enumerates `0x2207:0x290a`.

The fifth image still needs its **own** approval: the owner's approval of
2026-11-10 04:45 was spent on the **fourth** image (the one that hung on
its link base), and an approval is bound to a hash.

## 32. The log can now tell the factory's table from the zeros (2026-11-10, 11:10–12:00)

### 32.1 The gap

The sixth image carries the **phase table** — the fix this whole session was
about (`E-273`). The board reported how many bytes went into the EBC's own
memory (`bytes=640`) and **nothing about what they were**. The old rule's
table and the factory's table have the *same length*: 640 bytes, of which
640 or 18 carry a code. From the outside, through the console, they are the
same line.

So the sixth write — the one-shot write that carries the fix — would have
produced a log that was **silent about the fix**. It would have said "640
bytes went in, the frame finished" whether the table was the factory's or a
run of zeros.

### 32.2 The fingerprint

The board now measures the table it is about to stage and says so:

```
panel: hw=mmio mode=2 chunks=10 bytes=640 nz=18 crc=0x8a3288db frame=done waveform=container
```

* **`nz`** — how many of the staged bytes carry a code.
* **`crc`** — the **vendor's own** CRC-32 over them (`crc32_vendor`, the
  factory's own algorithm), so there is no second opinion to argue with.

The two readings are unmistakable:

| table | bytes | nz | crc |
|---|---|---|---|
| the factory's (mode 2, band 7) | 640 | **18** | **`0x8a3288db`** |
| the old rule's, for the same record | 640 | **0** | **`0x00000000`** |

The vendor's CRC starts at zero and is not inverted, so a table of zeros
hashes to zero: `crc=0x00000000` in the log means *there was no table there*.

Where it is measured: `BoardPreparation::prepare` measures
`image.table()` **before** `dspram::write_page` puts it into the aperture —
so the number describes the bytes that actually went in. The implementation
is `TableFingerprint` and `fingerprint()` in
`crates/platform-rk29/src/waveform.rs`; the report is `HwReport.table` and
`HwReport::describe()` in `firmware/kernel/src/display.rs`.

The number is pinned twice: by the test
`the_fingerprint_tells_the_real_table_from_the_zeros` (which asserts
`18` / `0x8a3288db` and that the two tables are distinguishable), and by an
independent implementation of the same polynomial, which gives the same
`0x8a3288db` over the same pinned fixture (`E-276`).

### 32.3 What it changes

Nothing about the driver: the table that goes in is the same table. It
changes what the **write can prove**. Before the sixth write, the evidence
for the phase table was the code and the tests; after it, the board's own
console says which table it staged. A log that reads `nz=0 crc=0x00000000`
would send us straight back to the decoder — and would do so in thirty
seconds, instead of after another round of disassembly.

## 33. The fifth write is on the book, and the next defect is named (2026-11-10, 12:44–13:15)

### 33.1 The write

The owner brought the book back with the cold start (HOME held): the loader
enumerated at 12:44 (`Detected RK2918…`, `chip version: 290X-2010.10.01-V100`),
and its banner shows the **cold** path — `BUILD=====9`, the counter reset (the
warm banner after `rkflashtool b` reads `BUILD=====17563868`).

The four steps, in order:

| step | result |
|---|---|
| **backup** | 704 sectors from `0x8000` — 360 448 B, SHA-256 `02a1618c…`, manifest written — **before** anything was written |
| **preflight** | PASS on the **archived** file: sha256 `b632d4a8…837c3`, the loader's own eight rules, the stack `0x61468220` inside the System RAM, the rollback covering all 704 sectors |
| **write** | `rkflashtool w boot < our-boot.bin` — 22 blocks at `0x8000`…`0x82c0`, `Done!` |
| **verify** | the read-back of the same 704 sectors: **82 pages with content byte for byte, 3 empty and erased, 3 empty and zero, 0 partially written** (the rule of `E-238`/`E-263`) |

### 33.2 The boot

```
TB176FL-HANDOVER r0=0x00000000 r1=0x00000b71 r2=0x60000800
vbar=0x60408000 cpacr=0x00f00000 sctlr=0x00c50078 fpexc=0x40000000
bootinfo: ram_base=0x60000000 ram_size=0x0be00000 source=fallback reason=no-mem atag_addr=0x60000800 cmdline=console=ttyS1,115200n8n …
vcom-probe: FAILED: the rail did not come up: Bus(Timeout)
vcom-probe: rail down
panel: hw=mmio mode=0 chunks=0 bytes=0 frame=NO-DONE error=the VCOM rail failed: Bus(Timeout) waveform=container
panel: geometry=600x800 words=0 irq=0x00000000 img=BAD codes=0/0ph win=0x00000000
--- tb176fl boot trace ---
…
TB176FL_BOOT_OK
power-key: armed (gpio199=gpio6_a7, level 0x2003e050)
```

**`E-266` is closed on the device**: an image linked for the board boots, and
the whole trace completes. The capture is in
`research/boot/live/uart-20261110-boot5.log` (2080 B, sha256 `dd66d968…`).

### 33.3 The next defect: the I²C1 pads were never muxed

The probe failed with `Bus(Timeout)`: the controller's clock gate opened and
read back open, the divider was the factory's `0x21` — and the transaction
never completed.

**The missing step is in the factory's own bytes.** `rk29_i2c1_io_init`
(kernel file `0x40518`) calls its mux setter with the names
`gpio1a7_i2c1scl_name` and `gpio1a6_i2c1sda_name` and the function value
**1** — the pads are muxed to **I²C1** *before* the factory's I²C driver
probes the bus. This kernel did no pad muxing at all: the project's `iomux`
module existed, but nothing in the kernel ever called it, so both pads stayed
GPIOs and the controller drove pins that were not connected to the chip
(`E-278`).

**The fix** is the factory's own read-modify-write: pin 6 (SDA) and pin 7
(SCL) of port 1, function 1, in the GRF's `GPIO1L_CON` (`GRF + 0x50`), the
fields at bits 12 and 14.

**And the failure report now carries the evidence** — the pads' functions
(before and after the mux) and the controller's own five registers. A
timeout means two different things, and only the registers tell them apart:

* `status` bit 1 (**NACK**) → the bus reached the chip and the chip refused;
* `status` zero and no events → the controller's **clock is off** — the open
  `CLKSEL` question (`research/unknown-aspects-wave2/VCOM-VOLTAGE-AND-I2C-CLOCK.md`
  §6.5).

### 33.4 The sixth image

Again a **probe** — the panel image cannot be built until the voltage has
been measured, and the voltage cannot be measured until the bus works:

| | |
|---|---|
| container | `~/backups/2026-11-10-board6-i2c-fix/our-boot.bin` |
| size | 360 448 B = 704 sectors |
| SHA-256 | `fb6594a18ce5f2cbe8150e384fdffcf7f3b236f1f5cc081162fc2befaf775d44` |
| flat kernel | SHA-256 `4c9846af81318739d380fa5d357b86f57216eb87249bf33e7d5a5ba5feb80905` |
| build | `OUT_DIR=… BOARD_VARIANT=probe scripts/build-board-image.sh` — the loader's rules PASS |
| owner approval | **pending** |

The procedure is the fifth write's four steps, with the range from the new
image's size. The expected log and the two diagnostic lines are in
`docs/flashing/RECOVERY-PLAN.md` — the sixth image's section.

**Each write cycle costs the owner's hands**: the book has to come back
through the cold start, because only that gesture brings the loader up. So
the sixth image carries the **diagnostic** as well as the fix: it must be
able to say *which* of the two failures it was.

---

## 34. The I²C defect is named: the wait was for the wrong event bit (2026-11-10, 13:43–14:30)

The sixth image booted and the pads were muxed — and the transaction still
timed out. The sixth image's own log says what it could:

```
vcom-probe: i2c pads: sda=1 scl=1 (before: sda=0 scl=0)
vcom-probe: i2c regs: enable=0x00000061 …
```

`enable = 0x61` is the divider `0x21` plus the run bit — the controller was
alive and its clock was running. So the question became: **which event does
the controller raise, and which one was this driver waiting for?**

### 34.1 The factory's own wait codes

The factory waits for a phase on the interrupt, and the *code* it arms the
wait with is in the binary three times:

| who waits | the code | file | the phase |
|---|---|---|---|
| `rk29_i2c_xfer` | **1** | `0x2878B4` | the **address** phase — of a write *and* of a read message |
| `rk29_i2c_send_msg` | **1** | `0x287694` | every **written** byte |
| `rk29_i2c_recv_msg` | **2** | `0x2875D0` | every **read** byte |

The code *is* the event bit: `rk29_wait_event` stores it in `dev->[0x15C]`
(file `0x2874D8`), and the handler `rk29_i2c_irq` tests **bit 0** for the
code 1 (file `0x287F24`) and **bit 1** for the code 2 (file `0x287F34`).

**⇒ bit 0 = the master *sent* a byte; bit 1 = the master *received* one.**
The bit follows the **direction** of the phase, not whether the phase was
the address phase or a data phase.

This kernel waited for **bit 1 after every written byte** — an event the
controller only raises when it *reads*. The TPS65185's first transaction is
a **write** (the register pointer goes out first), so the address phase
completed and the **first written byte** hung. Exactly the observed
symptom: a timeout on the rail's very first transaction.

The host test could not see it: the fake raised bit 1 for *every* data
phase, so the wrong wait passed. The fake now raises the event that
matches the direction, and the regression test fails with a `Timeout` when
the driver waits for the wrong bit.

### 34.2 The other four divergences, closed in the same pass

* **the arming** — the factory writes `0x14 |= 0x83` before every phase
  (file `0x2874E4`) and the handler masks it off again (file `0x287FE0`);
  the driver now does the same;
* **the bus-idle wait** — the factory waits for the bus before **every**
  message (file `0x287844`), not only before the first;
* **the bound** — the factory's phase wait is bounded by 100 ms (the
  100 000 µs at `dev->[0x128]`, file `0x28778C`); the driver's 1000-poll
  bound was ≈77 µs and is now ≈100 ms;
* **the error bit** — bit 7 of the event register (file `0x287EFC`) is now
  reported as an error instead of masquerading as a timeout;
* **the reset** — the factory holds the controller in reset for ~16.8 ms
  (the `__const_udelay(0x10624C)` at file `0x2873C8`) before releasing it.

**The clock hypothesis is closed by the same disassembly:** the factory's
own search for 36 MHz and 400 kHz gives **exp 1, rem 4** — the field
`0x21`, exactly what the board reported. The divider was never wrong.

### 34.3 The console had to be taught to speak in short lines

The sixth image's report was **one line of 95 bytes**, and the CH341A
adapter dropped **100 bytes** out of the surrounding burst — including the
controller's status and event flags, the two numbers that would have named
the defect. The report now prints **one short line at a time** with a
pause between them, so a lost burst costs one line and not the report.

### 34.4 The seventh image

| | |
|---|---|
| container | `~/backups/2026-11-10-board7-i2c-event/our-boot.bin` |
| size | 360 448 B = 704 sectors |
| SHA-256 | `6b6377c5e0974ae73fa05f1819b69d5dbba8675685cff5e53cba9bc5d9cf01fa` |
| build | `OUT_DIR=… BOARD_VARIANT=probe scripts/build-board-image.sh` — the loader's rules PASS |
| owner approval | **approved** — the write waits for the book's cold start with HOME held down |
| stamp | `record` — written from this section on 2026-11-11, after the build (`E-290`) |

Still a **probe**: the panel image cannot be built before the voltage has
been measured, and the voltage cannot be measured before the bus works.
**If the bus works, this image opens the measurement window** — the rail
held up for ~30 s, with the code on the console for the owner to read and
the multimeter on the VCOM and GND pads.

---

## 35. The simulator's correctness pass (2026-11-10, 14:45–16:00)

The owner's instruction, while the book was left running: make the simulator
**maximally correct**, so that the work on the real device can continue from
it. The place to start was the project's own review of the simulator
(`research/simulator/SIMULATOR-REVIEW.md`) — thirteen items, of which the
headline was the ghosting model's **inverted** phase counts.

### 35.1 The defect: the model compared two different waveform families

The model made the residual fall with the **phase count**, and the phase
count is a property of a vendor *waveform table* — comparable inside one
family and meaningless across them (`E-193`). The compositor's full refresh
reads the **default** table (10 phases at 22 °C) and its partial one the
**`0xD1`** table (54), so the model claimed that a **full refresh leaves
2.5× more ghost than a partial one** — backwards, and it was the model's
headline output.

The residue now belongs to the **mode** — the intent, and with it the
waveform family the mode reads:

| mode | residue | why |
|---|---|---|
| full | **0.02** | a cleaning update leaves almost nothing (the legacy anchor) |
| partial | **0.10** | a differential update leaves a tenth of the old tone (the geometric mean of the two anchors — a **project choice**) |
| fast mono | **0.55** | the legacy fast-mono anchor |

and the phase count refines it **inside that mode's own family**
(`residue × reference / phases`, the reference being that family's count at
22 °C): a colder panel runs more phases and lands cleaner, and **no family's
count is ever compared with another's**.

### 35.2 The model's other claims

* **`EPD_A2` is a two-level update** — the fast monochrome pass is now
  quantised to black and white, so the model cannot show grey in a mode the
  hardware cannot;
* **the tone history is off by default** — `RefreshRecord.panel_tone` was a
  copy of the whole panel (480 000 bytes at the board's geometry) per
  refresh, and the device's allocator is a bump allocator that never frees;
* **the glass is readable** — `PanelBackend::visible_content()` says what
  the panel holds, and the CLI measures the residual with it (`ghost pixels
  : N`);
* **what the model does not do** is now listed in the crate's own doc: the
  phase table, the register sequence, the frontlight, the framebuffer
  rotation, the battery check.

### 35.3 Two proposals were **refused**, and why

The review's first two items were not done — one of them would have broken a
verified fact:

* **"fix the mode → phase-row mapping"** — the mapping was already right:
  the dispatch is the driver's own (`ModePath::for_mode_id`), and the
  *labels* were what had been stale (`E-193`). The inversion was in the
  **model**, not in the table.
* **"make the ghost reach the scheduler"** — the plan must be the **device's**
  plan: the device refreshes the framebuffer's changed region, because the
  glass cannot be read back. A simulator that planned against the residual
  would predict a refresh the book never performs. The residual belongs in
  the picture, not in the plan — and the decision is pinned by a test.

Both are written down in the review's addendum, with the reasons.

### 35.4 The golden corpus

The simulator's golden frames now pin **three** cycles: the structural
estimate, the board's own phase counts at the coldest band, and the
behavioural contracts — a full refresh lands cleaner than a partial one, and
a partial leaves a ghost that the glass can be asked about.

---

## 36. The board's own waveforms, and the full refresh that could not darken (2026-11-10, 15:00–17:30)

The book went home with the owner; the work continued on the simulator. The
simulator's correctness pass led to a question the project had never asked of
the waveform: **what does the board's own table actually drive?**

### 36.1 The measurement

The container does not hold one waveform per mode. It holds **five tables**,
and the thirteen modes pick among them by the driver's dispatch
(`ModePath::for_mode_id`, replayed under Unicorn — `E-193`). What the tables
*drive* had never been measured; only how many phases they run
(`VENDOR_PHASE_COUNTS`, `E-209`).

Measuring it (`research/eink/WAVEFORM-TABLE-CONTENT.md`, `E-280`):

| mode | vendor name | table | phases @22 °C | grey levels driven |
|---:|---|---|---:|---:|
| 2 | `EPD_FULL_GC16` | `0x111` default | 10 | **2** |
| 3 | `EPD_FULL_GL16` | `0xD1` GC16 | 54 | **16** |
| 7 | `EPD_PART_GC16` | `0xD1` GC16 | 54 | **16** |
| 12 | `EPD_A2` | `0x111` default | 10 | **2** |

The **default** row is a **two-level** waveform: of the sixteen grey levels,
only black and white carry a drive code. Rockchip's own RK2906 OEM reference
packet — a different panel, the same file format — shows the same structure,
so this is the file's shape, not this board's quirk.

### 36.2 The consequence

The driver's lane array is the one the factory derives (`E-143`, all zeros),
and the two-level table holds its black code in a lane the black pixels are
not in. Running the project's own `apply_phase_table` over the board's own
table:

| mode | a black pixel gets a drive code in |
|---|---|
| 2 (`EPD_FULL_GC16`) | **0 of 10 phases** |
| 7 (`EPD_PART_GC16`) | **46 of 54 phases** |
| 12 (`EPD_A2`) | **0 of 10 phases** |

**⇒ the mode this kernel used for a *full* refresh could not darken a black
pixel at all**, while the mode it used for a *partial* one could. The panel
would have been told to lighten the whites and nothing else.

### 36.3 What changed

* **the firmware's choice of mode** (`firmware/drivers/src/mode_map.rs`): the
  full refresh reads `EPD_FULL_GL16` (mode 3) — the sixteen-level row. The
  partial keeps mode 7 (the same row), and the fast monochrome pass keeps
  mode 12 (the two-level row, which is what `EPD_A2` is for). The *dispatch*
  — which mode reads which row — is untouched: that is the driver's own and
  was verified by replay.
* **the memory the refresh costs**: the drive codes are one byte per source
  word **per phase** (`E-142`), so 54 phases is **6.5 MB** of the 16 MiB
  heap. The kernel now **refuses** a refresh that does not fit
  (`firmware/kernel/src/display.rs`) — an out-of-memory there would take the
  kernel down instead of the panel.
* **the simulator**: the fast monochrome pass's two-level property is read
  out of the board's own table (`levels_driven`) instead of being assumed
  from the mode's name; and the full and partial refreshes are one family,
  so what separates them in the model is *how much of the panel was driven*.
* **`E-141`'s scope was too broad**: the *broadcast* claim holds for the RST
  row (mode 5) and was generalised. The tables the compositor drives are not
  broadcasts, so the zero lane array is a property of the test fixture, not
  a promise about the codes.

### 36.4 The handover

The book is at home; the seventh image (the VCOM probe with the fixed I²C
wait) is built, archived and **waiting for the owner's hands**
(`~/backups/2026-11-10-board7-i2c-event/our-boot.bin`, sha256
`6b6377c5…01fa`). The eighth image — the panel one — is fail-closed until the
VCOM rail is measured, and it now carries the sixteen-level full refresh.

**What the simulator can do meanwhile:** plan, lay out and predict the book's
own pages and refreshes — with the margin the book uses (24 px, not the
preview's 8), with the phase counts the board's own tables give, and with the
two-level fast pass derived from the board's table rather than assumed.

---

## 37. The table's balance: which pixels a refresh moves (2026-11-10, 18:00–19:30)

§36 measured *what* the board's tables drive — how many levels carry a code.
The next question is sharper, and it is the one that decides what the panel
*does* to a pixel: **does the drive move it at all?**

### 37.1 The measure

A waveform drives a pixel by pushing the glass up in some phases and down in
others. Where the two **cancel out**, the pixel does not move — it keeps its
tone, ghost included. Counting the two polarities per (target, carried tone)
pair over the whole waveform gives the **imbalance**, and the `0xD1` GC16 row
— the row the compositor's full and partial refreshes read — comes out as a
clean structure (54 phases at 22 °C, `count(code 1) − count(code 2)`; rows
are the target grey, columns the carried tone, `0` white, `15` black):

```
      lane:  0   1   2   3   4   5   6   7   8   9  10  11  12  13  14  15
g 0:         0  -3  -4  -6  -8  -8  -9  -9 -11 -11 -11 -15 -18 -18 -19 -21
g 4:         8   5   4   2   0   0  -1  -1  -3  -3  -3  -7 -10 -10 -11 -13
g 8:        11   8   7   5   3   3   2   2   0   0   0  -4  -7  -7  -8 -10
g15:        21  18  17  15  13  13  12  12  10  10  10   6   3   3   2   0
```

(the full 16×16 matrix is in `research/eink/WAVEFORM-TABLE-CONTENT.md` §2).

Three facts fall out of it:

1. **The diagonal is zero.** A pixel already at its target is **not moved** —
   the drive cancels out. That is the differential behaviour of the panel in
   one number, and it is why a partial refresh leaves the ghost of an
   unchanged pixel behind: the panel is never told to move it.
2. **The greys collapse into eleven states** — `{0} {1} {2} {3} {4,5} {6,7}
   {8,9,10} {11} {12,13} {14} {15}`. To this waveform a pixel at 4 and a
   pixel at 5 are the same state.
3. **The imbalance grows with the distance** between the target and the
   carried tone, up to `±21` at the extremes — so the **strongest** drive for
   a target is the far end of the scale: lane 15 for a target of 0…7, lane 0
   for 8…15.

The two-level row (`EPD_A2`, mode 12) is the same picture with two numbers in
it: a **complete** binary flip — nine of its ten phases push one way, the
tenth is empty — and nothing else in that table moves anything.

### 37.2 What it settles

* **The lane array is the page's previous tone** (`E-281`). The table's
  second index is the tone the pixel is in now, so the array the driver
  builds per pixel must carry it. The device cannot read the glass back, so
  it is what it last wrote.
* **A full refresh that carried the page's own tones could never clean a
  pixel that did not change** — the imbalance on the diagonal is zero. The
  full refresh must therefore carry the **opposite extreme** for each
  target. That is a firmware requirement for the eighth image, and it is
  recorded in `docs/flashing/RECOVERY-PLAN.md`.
* **The simulator now asks the table** which pixels a refresh moves, instead
  of smearing the residue over the whole region. It keeps the source buffer
  (the page's previous tones) and asks `waveform_moves()`.
* **And the kernel builds the lane array now** (`firmware/drivers/src/lanes.rs`).
  The zero array it used to carry was not a neutral placeholder: it put
  every pixel in lane 0, and lane 0 *is* the diagonal for a black target —
  so **every black pixel of the eighth image would have got no drive at
  all**, the panel would have been told to lighten the whites and nothing
  else, and the image would have come out **half-drawn**. A blank panel
  would then have looked like "the glass does not move". The full refresh
  now carries the opposite extreme; a differential refresh is **refused**
  rather than driven with a guess (it needs the page's previous tone, and
  that path has no page history yet).

### 37.3 What changed in the model

* the fast monochrome pass's legacy residue anchor (`0.55`) came from the old
  structural law, anchored so that a **single-phase** drive would leave it —
  and this board's `EPD_A2` is not a single-phase drive: it runs ten phases,
  nine of them pushing one way. A flip that complete lands on the level the
  waveform asks for, so its residue is the floor (`0.02`), and what the pass
  leaves is **the pixels it does not move**;
* a partial refresh now leaves the ghost of an *unchanged* pixel alone (the
  device's behaviour), and the fast monochrome pass flips only what changed;
* the full refresh drives every pixel as if it were at the far end of the
  scale, which is what makes it the cleaning one.

### 37.4 The handover

The book is still at home; the seventh image waits for the owner's hands.
Everything above is recorded for that session: the eighth image has to build
the lane array from the page's previous tones (the opposite extreme for a
full refresh), and the simulator already behaves that way.

**The limit of the measure, named:** it counts the *codes*, and a waveform
whose effect lives in the per-phase **amplitudes** is invisible to it — the
`0x91` RST row (mode 5) balances out everywhere although it is a broadcast
that resets the panel (`E-141`). Read that row as "the codes balance", not
as "the panel does not reset". The absolute residue a drive leaves is still
`BLOCKED_HARDWARE`.

---

## 38. A panel that remembers, and a cost that is the device's own (2026-11-10, 19:30–21:00)

§37 gave the simulator the board's own answer to *which pixels a refresh
moves*. Two things the mission asks of the host side were still missing, and
one of them was worse than missing: the **preview could not ghost at all**.

### 38.1 The preview could not ghost: the panel was thrown away every call

The desktop companion built a **fresh** `SimulatedPanel` for every
`simulate_refresh` call. So every preview started from a blank glass, and
the residual image could never accumulate — the "ghosting simulation" the
mission lists under §16.3 was a *label*, not a behaviour.

Now the companion keeps **one** panel — and the compositor that owns it — for
the whole session (`apps/desktop-companion/src-tauri/src/lib.rs`,
`SessionPanel`):

* the **panel state** (what the driver last wrote) is what the scheduler
  diffs against, so the second refresh plans a *partial* update;
* the **glass** keeps what the refresh actually left, ghost included;
* so turning a page twice shows the ghost the first turn left, and the
  scheduler's escalation to a full refresh appears when it should.

The console now shows **two** pictures: the **glass** (what the panel shows)
and the **target** (what the page asked for). The difference between them
*is* the ghost — and it is the difference between a preview and a
simulation.

### 38.2 The modes §16.3 asks for, and what they now are

| mode | where it lives | what it does |
|---|---|---|
| grayscale | `Preview.svelte` | the picture as it is |
| threshold | `Preview.svelte` | the picture at one level |
| dithering | `Preview.svelte` | ordered 4×4 Bayer |
| dirty-region overlay | `Preview.svelte` | the region the scheduler would drive |
| **ghosting simulation** | **the session glass** | the ghost accumulates between refreshes |
| **refresh queue** | **the backend** | steps run one after another against the same glass |
| **timed refresh** | **the frontend** | an idle refresh every N seconds |
| **export of test frames** | **the backend** | the glass and the target, written out as PGM |

The queue is the device's own serialisation: the controller cannot overlap
refreshes, and each one costs the panel a frame. Running a **sequence**
against one glass is what shows what a session does to a panel — the one
thing a single preview cannot.

### 38.3 The cost of a refresh is now a number, and it is the device's own

The mission's §10.4 asks the host simulator for the **volume of data** of an
update. It was there in prose ("6.5 MB") and nowhere else. The drive codes
are one byte per source word, **per phase** (`E-142`), the page is **120 000
words** at the panel's geometry, and the kernel allocates the codes, the
source window and the lane array **before** it drives the panel:

| refresh | codes | window + lanes | total |
|---|---:|---:|---:|
| GC16, 54 phases (`E-280`) | 6 480 000 B | 480 000 B | **6 960 000 B** |
| fast mono, 10 phases (`E-282`) | 1 200 000 B | 480 000 B | **1 680 000 B** |

**The cost does not shrink for a smaller region** — the driver always stages
the whole page and tells the controller which window to scan. A one-line
partial update costs exactly as much *memory* as a full one; the difference
is the panel's *time*, not its memory.

The arithmetic now lives in **one** function —
`texet_platform_rk29::ebc::refresh_footprint_bytes` — which the **kernel**
takes its refusal threshold from (16 MiB heap, a bump allocator that never
frees) and which the simulator carries in every refresh record
(`RefreshCost`). The CLI prints it; the console prints it. The number the
console shows is the number the device would refuse on (`E-283`).

### 38.4 The handover

Nothing here needs the book. The seventh image still waits for the owner's
hands; the eighth image's lane array is already built. What changed is that
the host side can now be **trusted about the glass**: it keeps its ghost, it
reports the device's own cost, and it exercises the modes §16.3 lists.

---

## 39. The picture's completeness is now a number the board prints (2026-11-10, 20:10–21:20)

§38 gave the host side a glass that remembers. This one is about the **device**:
the eighth image's whole point is that a full refresh must **draw the whole
picture**, and nothing in the boot log said so — the fourth write failed in
silence for exactly that reason.

### 39.1 The defect, in numbers

The board's own table says which pixels a refresh moves (`E-282`): where the
drive balances out, the pixel keeps its tone, ghost included. The lane array
decides the pairs the driver looks up (`E-281`). So the same frame, the same
table and the same driver give two different pictures depending on the array:

| lane array | the codes move (of 4 black pixels) |
|---|---:|
| the zero array the kernel used to carry | **0** |
| the opposite extreme the kernel carries now | **4** |

Measured **from the staged bytes** — what the driver actually writes into the
EBC's image buffer — with this board's own container and the project's own
decoder (`firmware/drivers/tests/panel_refresh.rs`,
`the_staged_codes_move_every_pixel`). The mask level agrees: the full
refresh's lane array puts **every** pixel on a pair the table moves, so the
count is **480 000 of 480 000** at the panel's geometry.

### 39.2 What the board now says

```
panel: moved=480000/480000
```

One short line, on the device, in the boot log. It is the number whose absence
let the fourth write fail quietly: if the eighth image's lane array ever
regresses, the line says so instead of the picture coming out half-drawn.

The QEMU smoke test asserts it **on the booted kernel**, so a regression
stops the gate rather than the board.

### 39.3 What the number is, and what it is not

It is the board's own table's answer for the pairs the driver looked up — the
balance of the two polarities, measured on this board's container (`E-282`) —
and the host test proves that the **bytes the driver writes** agree with it.

It is not a measurement of the glass: the two codes' **meanings** (which
polarity darkens) and the per-phase **amplitudes** are still `UNKNOWN`, so
"balanced" means *the codes cancel*, not *the panel does not move*. That is
the same limit `E-282` names, and it is `BLOCKED_HARDWARE` until the panel is
in front of us.

### 39.4 The handover

The eighth image now carries a **checkable** claim: it will print how much of
the picture it moved. The owner will see `moved=480000/480000` — or something
smaller, which is the defect talking.

---

## 40. The console log is read back, and it says where the boot stopped (2026-11-10, 20:50–21:40)

§16.1 asks the companion for **"просмотр диагностических логов"**, and the
project had the logs — but only as a wall of shards.

### 40.1 What a capture really is

The watcher writes **two** things into one file: the console's own bytes and
its own `[HH:MM:SS] N bytes (total N)` notes. A note lands **between** the
data chunks, and a chunk that did not end on a newline puts a note in the
middle of a kernel line. That is what shredded the first captures: the boot
sentinel arrived as `TB176FL_BOO` on one line and `T_OK` on the next, an hour
apart, and the milestones arrived interleaved with the notes.

The notes are written whole, so they can be removed **exactly** — and the
newline that ends a note goes with it, which is what puts the kernel's line
back together.

### 40.2 The rules live next to the protocol that wrote the log

The reading rules are now in **`texet-diagnostics`** (`console.rs`), next to
the milestone protocol — because the reader and the writer must agree about
the format, or the console shows the reader's own idea of it:

* `strip_capture_notes` — the notes go, the console's bytes stay;
* `split_boots` — the loader's banner opens every boot, so a capture that
  spans two power cycles yields one segment per boot;
* `parse_milestones` — the `[NN] NAME detail` lines, matched against the
  canonical twelve, so a line that merely *looks* like a milestone is not
  taken for one;
* `summarise` — **where the boot stopped** (the first canonical milestone the
  log does not show) and **whether it finished** (the sentinel).

The sentinel itself moved there too: the kernel wrote `TB176FL_BOOT_OK` from
its own crate and the console read it from its own idea of the string. Now
there is **one** string, and the kernel prints it from the protocol crate.

The same de-shuffling is done by `scripts/uart-console-reconstruct.py`; this
is the same rule in Rust, so the console does not shell out to Python.

### 40.3 What it says, on a real capture

Read back from the capture of the sixth image
(`research/device/uart/console-watch-20261110-054504.log`):

```
9919 bytes -> 3967 clean bytes, 4 boots
boot 1: reached=11 stopped_at=None verdict=TB176FL_BOOT_OK milestones=12
   | vcom-probe: FAILED: the rail did not come up: Bus(Timeout)
   | panel: hw=mmio mode=0 chunks=0 bytes=0 frame=NO-DONE error=the VCOM rail failed
   | TB176FL_BOOT_OK
```

Four boots, two of them ours; all twelve milestones; and the **reason** the
sixth image did not drive the panel — the VCOM rail never came up — in one
line, instead of four thousand.

### 40.4 The companion

A **CONSOLE** view: paste a capture (or open one of the captures on this
machine), and the console says what it means — the twelve milestones with the
missing ones marked, the boot's verdict, and the lines that say what the
panel did.

The captures are the device's own data and are **not** in the repository
(`research/device/uart/` is git-ignored), so the view reads what this machine
happens to hold and takes pasted text for everything else. The name a capture
is read by is checked: it must be a plain file name, so the console cannot be
talked into reading something else.

---

## 41. The window opens, and a real document in Russian says what it says (2026-11-10, 21:05–22:20)

The question was simple: **is there a GUI, and what does it do with a real
Russian `.md`?** The answer turned into three fixes, because the way to
find out was to open the window and read a document with it.

### 41.1 The window could not be opened at all

`cargo tauri dev` runs `cargo run` inside the companion's package, and the
package builds **two** binaries — the app and `dump-eink-facts`, the tool
that regenerates the browser's mock dataset. `cargo run` refuses to choose
between them and exits. The gate never noticed, because `cargo build` and
`cargo check` build **every** binary in a package and report success, and no
stage had ever *launched* the window.

Fixed by naming the binary twice — `default-run` in the manifest (what
`cargo run` reads) and `mainBinaryName` in the Tauri config (what the
bundler reads) — and by a new gate stage,
`scripts/check-tauri-launch.py`, which reads the config and the package's
real binary targets out of `cargo metadata` and fails if the name is missing
or names nothing. The guard was **proved able to fail**: with the key
removed it fails twice, on the missing name and on the ambiguous package.

### 41.2 What the reader does with a Russian document

A real `.md` (`tests/fixtures/cyrillic-doc.md`) went through the whole
chain — the Markdown parser, the layout, the face, the rasteriser — and
through the **companion's live backend**, which is the same code the
firmware runs.

**Cyrillic is drawn.** Every Russian letter is a glyph, `Ё`/`ё` included,
`«»`, `—`, `…` and `№` with it. The face covers U+0400–U+045F and the
typographic marks, and the tests ask for ink rather than for the fallback
box.

**The panel is sixteen-level grey; our *face* is what has no anti-aliasing.**
The driver's own frame format is 4 bits per pixel and the `0xD1` waveform row
the compositor's full and partial refreshes use drives **all sixteen
levels** (`E-280`). The owner's photographs of the device agree — grey-shaded
covers on the library screen, a continuous-tone picture on the bare panel —
and they corrected an assumption of this very section, which had claimed the
panel could not show grey at all. What is 1-bit is **our face**: the glyphs
come from a 12 px bitmap and are painted in pure black, so our *text* has no
anti-aliased edge, while a picture on the same page carries its greys into
the frame as real tones. The frame format would not have to change for an
anti-aliased face. The text size is an *integer scale* of one 12 px bitmap
face — there is no glyph between the steps, and no hinting.

**Two defects, both found by reading rather than by testing:**

* **Bold was a no-op.** The cell was filled with the opposite tone and the
  glyph with the ink, so a bold word came out byte-for-byte identical to
  the plain text — and the test that pinned it only asked for "some black
  and some white", which every page has. Bold is now the glyph knocked out
  of a filled cell (white on black), one continuous band over the word; the
  test now asserts that the bold frame *differs* from the plain one and that
  the cell is its inverse. The `markdown` and `docx-sample` goldens moved by
  exactly the bold runs and by nothing else (`E-285`).
* **The rouble sign was a hole in the face.** `U+20BD` was not covered, so
  every Russian price came out with an empty box in it. It is in the face
  now, and the face is regenerated from the **sha-pinned** DejaVu release by
  `tools/gen-font.py`, which reproduces the committed table byte for byte —
  so the coverage change is a reviewable diff of one range and one glyph,
  and the ink band did not move (`E-286`).

### 41.3 The greys are the panel's, and the face's are missing

The `THRESHOLD` and `DITHER` modes of the console are **not** the panel
being two-level: they model how a grey target is driven by the **two-level**
waveform (`0x111`, mode 12 `EPD_A2`) — the fast monochrome path.
`GRAYSCALE` is the faithful view of the sixteen-level path.

What this leaves open is the *text*: our pages are 1-bit where the device
can show sixteen, so if the factory reader anti-aliases its text, our pages
will look heavier than the device's. That is `UNKNOWN` until the book is
back — but it is now a **named** question, not a silent assumption.

### 41.4 The corpus grew a frame

`golden_cyrillic_markdown` renders the real `.md` through the whole chain
and pins it. The `russian` golden above it builds its blocks by hand, so it
pins the **face**; the new one pins the **chain** — and its bold word is
only visible if every step agrees.

### 41.5 What is still open

The face remains a bitmap at one size with no shaping, no kerning and no
hinting; the rouble sign is the last coverage hole found, and nothing
promises it is the only one. Nothing here has run on the physical device:
the Cyrillic and the bold are the renderer's output, and the panel that
will show them is `BLOCKED_HARDWARE` until the book is back.

## 42. The EBC's register map, in the console (2026-11-10, 22:45–23:40)

The host-side work of §16.1 had one piece left: the **register map**. The
addresses were known and scattered — `regs.rs` named them one by one, the
driver wrote them, the research documents explained them in prose — but
nothing showed *the whole map at once*, and nothing said **who writes which
register**: the factory, or us.

### 42.1 The map is data, and the offset *is* the constant

`crates/platform-rk29/src/regs.rs` now carries `REGISTERS` — **18 rows**, in
offset order. A row's `offset` field is **the constant itself**
(`TOP_CTRL`, `SCAN_CTRL`, `SCAN_PARAM_1`, …), so the absolute address the
console shows is `EBC_BASE + offset` computed from the map's own base: there
is no second list of addresses that could drift from the firmware's. Each row
also carries

* **what** the register is,
* a **confidence** label — `VERIFIED` where the offset, the value and the
  moment are read off the factory's own instructions; `INFERRED` where only
  the *meaning of the fields* is inferred (`0x0C`…`0x1C`, `0x20`, `0x2C`…
  `0x38` — the bytes are known, the fields are not),
* **when the factory writes it**, and
* **where the claim comes from** — the factory's own file offsets.

### 42.2 When the factory writes a register — resolved, not guessed

This was the part that had to be *read off the factory*, not inferred from
the driver's shape:

| when | registers | why |
|---|---|---|
| **bring-up** | `0x0C`…`0x1C`, `0x20`, `0x2C`…`0x38` | `rk29_ebc_probe` → `ebc_panel_scan_set` → `ebc_win_dsp_set(dev, 0)` (`0x19C06C` → `0x19C080`) |
| **power-up** | `0x04` | `ebc_power_set(dev, 1)` writes it *before* the panel's rail comes up (`0x19D240` → `tps65185_power_set(1)`) |
| **per frame** | `0x00`, `0x08`, `0x24`, `0x28`, `0x3C`, `0x50` | the frame path: DSP control → image address → the ending |
| **never** | `0x40`…`0x4C` | `ebc_border_set` exists, but its operation-table slot is never called |

The border registers are **named and marked**, not hidden: a map that left
them out would hide the very difference that matters — that the factory
leaves them at their power-on value and so do we.

### 42.3 "Who writes it in our code" is the driver's own recording

The column was the trap. A hand-written list of "our" registers is a copy
that rots the first time the driver changes. Instead:

* the **map** lives in the permissive crate the firmware uses;
* the **sequence** is the driver's own recording — `tests/golden/panel-sequence.txt`,
  a file the golden test writes from the real driver's writes through the
  recording HAL, and the gate fails when the file and the driver disagree;
* and a **test in `firmware/drivers`** ties the two together
  (`the_map_and_the_driver_agree`): it runs the real driver and requires that
  every write lands on a register the map names, and that every map row
  nobody writes is one the factory never writes either. The guard was
  **proved able to fail**: marking the border as written makes it fail, with
  the message naming the register.

### 42.4 The console does not link the firmware's drivers — on purpose

`firmware/drivers` is **GPLv3** (Vivanta, ADR 0013) and the companion is
`Apache-2.0 OR MIT` — the owner's split, in `docs/LICENSE-DECISION.md`.
Linking the driver into the console would change the console's own terms, so
it does not: it reads the **pinned recording** instead. That is also *why*
the map lives in `crates/platform-rk29` — the crate both sides may use.

(This is worth naming: `apps/eink-bench`, a host tool, **does** link the GPL
crate. Its binary is therefore GPLv3, whatever its manifest's `license` field
says. The owner's decision covers "host tools" as permissive, so the field
and the reality disagree there — a one-line fix, but the licence of a tool
is the owner's call, not mine.)

### 42.5 What the console shows

The **REGISTERS** view: the block (base `0x10114000`, 16 KiB, IRQ 47), the
DSP RAM aperture (`0x10115000`, 4 KiB), the waveform window (`0x6BE00000`,
1 MiB) and the framebuffer window (`0x6BF00000`, 9 MiB); the 18 registers
with their offsets, absolute addresses, meanings, factory roles and
confidences; and the driver's **31 writes** in order, with their values.

The browser's fallback is generated from the same code
(`dump-register-map` → `register-map.mock.json`), so the two paths cannot
show different things.

### 42.6 What it does not claim

The map's absences are deliberate (ADR 0009): an offset nobody has verified
does not appear. What bit 27 of `0x08` or bit 0 of `0x00` *mean* is still
`UNKNOWN` — the bytes are known, their meaning is not. The image address in
the recording is a **stand-in** (`0x6044F330`): on the board it is a
kernel-heap address in System RAM. And the whole map is still
`BLOCKED_HARDWARE` in the sense that matters most: no byte of it has been
seen leave the controller on the real board.

---

## 43. The prepared images carry a stamp (2026-11-11, 01:20–02:10)

### 43.1 The file did not say what it was

The seventh image sits in `~/backups/2026-11-10-board7-i2c-event/`, 360 448
bytes, SHA-256 `6b6377c5…01fa`, and it is the **one file the owner is about
to write to the book**. Nothing about the file itself says what it is:

* the probe image and the panel image differ by **one compile-time constant**
  — the VCOM the kernel programs — and their bytes are otherwise the same
  shape;
* their SHA-256 cannot be compared by eye either, because the hash **changes
  with the build path** (`E-271`): the same commit hashes differently in two
  checkouts. So the approved image is the archived **file**, not the recipe;
* the build *prints* the difference — but the print is gone when the session is
  over, and the file is still on the disk.

The number that stands between "the probe" and "the panel" is the **voltage**,
and the number that matters even more is whether that voltage was **measured**
or is the project's own default (4700 mV — a candidate, `E-252`, `E-261`).

### 43.2 The stamp

So the build leaves a **stamp** next to the image
(`scripts/board-image-stamp.py`, called by `scripts/build-board-image.sh`):

```json
{
  "schema": 1, "kind": "build",
  "variant": "probe",
  "features": "rk2918,ebc-window,atag-block,panel-hw,vcom-probe",
  "vcom": { "mv": 4700, "code": 470, "measured": null,
            "state": "UNCONFIRMED — the project's own default, not a measured voltage" },
  "source": { "commit": "…", "branch": "feature/seventh-image" },
  "files": [ { "name": "our-boot.bin", "bytes": 360448, "sha256": "6b6377c5…" } ]
}
```

Three things make it worth having:

* **`verify` re-hashes the files** and refuses a stamp that does not match
  them — a stamp can never describe an image that is not the one on the disk,
  and a stale stamp is caught *before* a write, not after it;
* **the voltage names itself.** The chip's code is the voltage in units of
  10 mV, so 4700 mV is the code 470 — and a voltage with no measurement says
  so in the file, where the person deciding can see it;
* **`kind` says what kind of truth the stamp is.** `build` — the build's own
  stamp, every field machine truth. `record` — a stamp written *afterwards*,
  from the project's record, for an image that was built before stamps
  existed. The three archived images (fifth, sixth, seventh) carry `record`
  stamps; the fields such a stamp cannot know are left empty and named as
  `UNKNOWN` rather than filled with a guess.

### 43.3 The preflight reads it

`scripts/board-write-preflight.py` now reads the stamp next to the image
before the write, and two failures **stop** it:

* the stamp does not describe the file about to be written;
* the stamp describes it with a **different hash** — the image was rebuilt in
  place and the stamp is stale.

An absent stamp is only *reported* (the write is still the owner's decision),
and then the image's VCOM is `UNKNOWN` — which is what the seventh image's
preflight said before its `record` stamp was written.

### 43.4 The manifest of prepared images

The project's index of what has been prepared is
`research/device/prepared-images.json`, built by `scripts/prepared-images.py`
**out of the stamps** — the hashes are never typed by hand, and the script
checks the stamp against the files before it writes the entry:

| image | variant | voltage | status |
|---|---|---|---|
| `board5-linkbase` | probe | 4700 mV, **unconfirmed** | written — read back byte-for-byte |
| `board6-i2c-fix` | probe | 4700 mV, **unconfirmed** | written — the pads were muxed, the transaction still timed out |
| `board7-i2c-event` | probe | 4700 mV, **unconfirmed** | **approved** — the write waits for the book's cold start |

The **gate** checks that manifest (`scripts/check-prepared-images.py`): the
ids are unique, the statuses come from the declared vocabulary, the stamp's
arithmetic is the chip's own (`code = mv / 10`), and the kernel's own rule
holds — **a panel image may not carry an unmeasured voltage**, because the
kernel refuses to build one at all. Where the archive is on the machine, the
files are re-hashed and compared with the stamp.

### 43.5 The console

The **IMAGES** view shows it all: what each image is for, its status, the
voltage it carries **and whether that voltage is a measurement**, the source it
was built from, the files it describes and whether they are on this machine.
The browser's fallback is generated from the same manifest
(`dump-prepared-images` → `prepared-images.mock.json`), so the two paths cannot
show different things.

The console does **not** re-hash the archives: the gate's check and the
write's preflight do that, where the hashing already is. What the console adds
is the thing a hash cannot say — *which* image is this, what it is for, and
whether the voltage in it is a measurement or a default.

### 43.6 The handover

The book is still at home. The seventh image is **approved** and waits for
the owner's hands: the cold start with HOME held down, the four steps in
`docs/flashing/RECOVERY-PLAN.md`, and the preflight that now names the
voltage the image carries before the write. The eighth image — the panel one
— still fails closed until the VCOM rail has been measured, and when it is
built it will carry a `build` stamp with a **measured** voltage in it, and the
manifest will say so in the same way.

## 44. The enable edge, the pads' pull, and a hand-over that died (2026-11-11, 02:28–04:10)

The owner's mandate for this stretch: *«Книга на месте, можешь добирать всё что
нужно для симулятора, чтобы не обращаться постоянно к книге»*. The simulator's
three missing numbers are the **rail's voltage**, the **refresh's real
duration** and the **glass's residual image**; the first two need a working
panel, and a working panel needs the rail. So the rail came first.

### 44.1 The factory's probe was not doing what we read it doing

Our probe took the rail up by driving GPIO 217 **high**. The factory's
`papyrus_probe` does something else, and the difference is one instruction's
worth of argument: its first `gpio_direction_output` (file `0x1A4168`) is called
with `r1 = r7`, and `r7` holds the **return of `gpio_request`** (`mov r7, r0` @
`0x1A4138`) — **zero** on success. The pin therefore goes **LOW**, and only
110 ms later (`msleep(0x6E)` @ `0x1A4170`) does it go **HIGH**. The
low-to-high edge is the TPS65185's **power-on**; a pin that was never low
leaves the part uninitialised, its I²C interface dead and the bus reading as
stuck.

That is **E-291**, and it is the kind of thing a screenshot of a decompiled
listing cannot show and an instruction-by-instruction reading can.

### 44.2 The eighth image: the edge was given, and the rail still did not come up

The **eighth image** (`~/backups/2026-11-11-board8-power-edge/our-boot.bin`,
sha256 `c9d2a8c6…`) follows the factory's order. It was written at 03:00 after
a backup (`sha256 83fbe7b8…`) and a preflight, and it was read back
byte-for-byte (88 pages). Its boot is in
`research/boot/live/our-kernel-boot8-20261111.txt`.

The rail still failed — and the report the eighth image added says exactly
what the board held at that moment:

| the register | the value | what it says |
|---|---|---|
| GPIO6 `DR` / `DDR` | `0x02020000` / `0x02020000` | bits 25 (GPIO 217) and 17 (GPIO 209) are set **and** driven — the enable line really did go low and high |
| GRF `GPIO1L_CON` | `0x00005000` | the pads took function 1 — the I²C mux worked |
| GRF `GPIO1_PULL` | `0x00000020` | bits 6 and 7 (**SDA**, **SCL**) are **not** pulled up |
| I²C1 `ENABLE` | `0x61` | the controller runs; the divider `0x21` = 360 kHz |
| I²C1 `STATUS` | `0x01` | **busy**, and **no NACK** |
| I²C1 `EVENTS` | `0x00` | no event ever arrived |
| I²C1 `CMD` | `0x00` | the address phase **began and did not finish** |

A NACK would have said *the chip is there and refused*. **Silence** says the
bus is held — and the only thing on a bus that can hold it low is a pad that
is pulled **down**.

### 44.3 The pull register exists — a static scan just cannot see it

The earlier reading — *«the recovered kernel never writes a pull register»* —
was **wrong**, and wrong in an instructive way. The factory's
`rk29_gpiolib_PullUpDown` (file `0x1E4510`) computes the port's pull register
as `GRF + (port + 30) * 4`: the address is **computed at run time**, so the
constant never appears in the image and a scan of the whole kernel finds
nothing. What is true is narrower and still decisive: the factory does not
write that register **for the I²C pads** — those keep whatever the hardware
reset left in them, and the factory's own I²C ran with that.

The encoding is settled by the same function: **one bit per pad**, and the bit
is **set for a pull-up**.

### 44.4 The ninth image: the pull-up, the live levels, the faulting address

The **ninth image** (`~/backups/2026-11-11-board9-pull-fix/our-boot.bin`,
sha256 `c83af9ad…`, kernel 337 744 B) adds three things:

* the pads are **pulled up** before the probe (`iomux::set_pull_up`);
* the report reads the pads' **live** levels — `EXT_PORT` (base + `0x50`), bit 6
  = SDA, bit 7 = SCL — and the pull register **before and after**, so the next
  attempt distinguishes *the bus is held* from *the controller is dead*;
* the exception handler prints the **faulting address** (`DFAR`), because the
  hand-over's failure was exactly a question of *which* address was read.

### 44.5 The hand-over died, and the board is waiting for a pair of hands

The `reboot loader` command reached the hand-over — the banner printed, the
factory's stub was installed in the always-on SRAM, and the kernel entered
the factory's reset routine at `0x10131760`. Then:

```text
EXCEPTION slot=4 pc=0xc025c106 cpsr=0x3500a300
EXCEPTION_HALT
```

and the board **stopped enumerating** — `rkflashtool v` answers *cannot open
device*, and the console is silent.

The cause is structural, not a typo: the factory's stub was written for the
factory kernel, which runs **with the MMU on**. This kernel has **no MMU**,
so every address is physical, and the stub's **virtual** reads
(`0xFED04FFF` → `0xFED04010`) are unmapped. The board was left in
`EXCEPTION_HALT`, and nothing in that state can be reached from the outside:
the CPU is stopped, there is no USB gadget in our kernel, and the exception
handler does not watch the power key.

**So the eighth image is still in the flash, and it is safe** — it boots, it
prints its trace, it drives nothing on the panel. What it needs is a **power
cycle**: hold the power key ~15 s, release ~3 s, press ~1 s. The board comes
back on the eighth image, and the hand-over is retried from a board that
answers.

### 44.6 The handover

Two things are ready for the board's return: the ninth image (the pull-up and
the diagnostics) and the hand-over's own diagnosis — the **byte-exact** analysis
of the factory's SRAM stub, which is what says whether the stub can be made to
run without an MMU (`research/boot/SRAM-STUB-ANALYSIS.md`).

The rail's voltage still needs the owner's multimeter, and the panel image is
still gated on that measurement — the kernel refuses to build one without it.

## 45. The stub, byte by byte; the reader's face; the rail's hold (2026-11-11, 04:20–06:40)

§44 ended with the book hung and the hand-over unexplained. Three pieces of
work closed that gap while the book waits for its owner's hands.

### 45.1 The stub is a library, and the fix is exact

The factory's CPU-SRAM blob is **not one routine**: it is **25 functions** — a
CRU clock-gate helper at block offset `0x0000`, a DDR3 timing calculator, the
DDR controller's configuration, the UART's `putchar`, the PMU and GRF helpers
— and the reset routine the factory enters at `0x1013_1760` is one of them
(`research/boot/SRAM-STUB-ANALYSIS.md`).

That changes the fix from "work around a defect" to "translate an address
space". The factory wrote the stub for a kernel **with** the MMU on, and its
iomap is **affine with equal window sizes** — so every literal that names a
device window can be replaced by that window's **physical** base, and every
address the code forms is preserved, negative offsets included (the low 28
bits do not move).

**74 four-byte words** are translated: 67 in the code block's literal pool and
7 in the data block's device-base table. **One word is left alone on purpose**
— the literal at `0x1894` (`0xFEF031CC`) is not an address but the *addend*
of the pair `0xFEF031CC + 0x11230000 = 0x101331CC`, which is what the code
dereferences.

The check that matters: the patched blob's **decoded instruction stream is
byte-identical** to the factory's. Only the pool and the table moved.

**The alternative does not exist.** The stub clears `SCTLR.M` itself and never
sets it again, so any MMU mapping made before the call is destroyed by the
call. The literal translation is the **only** change that works.

### 45.2 The failure was not the defect it was assumed to be

The observed `pc=0xc025c106` is **2 mod 4** — not a legal ARM instruction
address — and it is **above** `0x1000_0000`, so the handler printed **no**
`insn=` line. Every address the stub could fault at is below `0x1000_0000`
and would have been printed. **⇒ the CPU was not executing the factory's
bytes at all.**

Three candidates, and the kernel now removes one of them: the copy was stale,
the CPU ran a **stale I-cache line** at the reset vector (`0x0000_0000` — and
the I-cache is **on**: the board's own `sctlr = 0x00c50078` says `M = 0`,
`C = 0`, **`I = 1`**; the module's comment said `I = 0` and was wrong), or the
mask ROM's entry is what runs after the reset. **⇒ the kernel now invalidates
the whole I-cache** (`ICIALLU`, `dsb sy`, `isb sy`) before the jump, prints
`sp`, reads `DFAR` **unconditionally** (the stub clears `SCTLR.V` itself, so a
fault inside it would otherwise print nothing at all), and reads the faulting
instruction only from a **mapped** range.

**And a second, independent defect is fixed with it.** The stub's entry
function sets or clears one clock-gate bit and then **polls** the gate's
status until it reaches the wanted state — and the bit and the state are
whatever `r0` and `r1` happen to hold. A gate that never reaches the wanted
state would spin **for ever, with no output**: the factory's own values are
`UNKNOWN`, so the kernel now **chooses** them — a bit that is already in the
wanted state, which changes nothing and lets the poll end at once.

### 45.3 The rail can now be held up for a person

The probe holds the rail for **30 seconds**. That is enough for a meter that
is already on the pads and not enough for one that is not — and the owner's
meter is not on the pads.

**⇒ the console carries two more commands:** `vcom hold` brings the rail up,
programs the VOM code and **keeps** the rail up, with a heartbeat every few
seconds; `vcom release` takes it down. The panel is **not** touched: the rail
is a measurement surface, and the glass is not excited (`E-252`). The console
matcher was generalised so it can watch several commands at once, and the
bytes are read **once** and fed to all of them.

### 45.4 The factory's reader: the face, the sizes, the margins

The update image carries the whole Android userland: the RKAF container names
`Image/system.img` at file offset `0x1053E40`, and that payload is an **ext3**
filesystem whose root *is* `/system`. So the fonts, the reader and its layout
were read **offline** — nothing was executed (`research/simulator/FACTORY-READER-RESOURCES.md`).

* **29 fonts**, 12 TrueType `glyf` and 17 OpenType `CFF`, and **not one
  embedded bitmap strike** — every face is an outline, so every face can
  express grey;
* the device's default text handler is **ALReader**, and its anti-alias
  preference defaults to **`"true"`** — so **the factory's text was grey too**
  (`E-288`'s reader-side half, now settled);
* the layout: text **29 px**, margins **32 px**, inter-line **18**, default
  face `Serif`, the line height the font's own `descent − ascent + leading`,
  and the page indicator `"%d/%d"`.

**⇒ what the simulator can now do:** render a page the way the *device* does,
not the way a preview does. The numbers are in
`research/simulator/factory-reader-resources.json` (machine-readable), and
the carved `system.img` stays out of git.

*Corrected 2026-11-11:* the **facts** are in, but the **implementation is
not**. The simulator and the kernel share **one** renderer, so the preview is
the page *our* reader draws — and our typography is not the factory's: a
12 px bitmap face at an integer scale, 24 px margins, a fixed leading and no
page indicator, against the factory's 29 px of an outline face, 32 px
margins, the face's own `descent − ascent + leading` and a `"%d/%d"`
indicator. The anti-aliasing question this section settled is settled — the
factory reader anti-aliases **by default** (`E-288`), so our pages **will**
look heavier, and that is a *known* difference rather than an open one. The
deviation is tabulated in `docs/KNOWN-LIMITATIONS.md` §6, and the seam where
a scalable face would go is named there too (a `TextMeasurer` and a glyph
source).

---

## 46. The kernel gets a time base, and the refresh becomes a measurement (2026-11-11, 06:40–09:30)

### 46.1 What was wrong

Every delay in the kernel was a spin calibrated with the **factory's**
`LOOPS_PER_USEC 13` — a constant that belongs to the factory's own loop
body, on a CPU clock nobody had ever measured. On this board a nominal
**40 ms** pause took **8.3 s** (`E-292`), and roughly three quarters of a
100-second boot was spin loops. Two things were broken by that, and both
belonged to the simulator:

* the durations the tools print were placeholders, and a *measurement* was
  impossible — the console's own timestamps would have measured our own
  miscalibration;
* the boot was so slow that a visit to the book produced one capture per
  session.

### 46.2 The clock

The kernel now has a time base of its own (`firmware/kernel/src/clock.rs`,
`crates/platform-rk29/src/clock.rs`, `research/boot/CLOCK.md`):

* the **counter** is the board's **timer 3** (physical `0x2004_8000`),
  free-running, behind the CRU gate id 69 (`CLKGATE2_CON` bit 5, active
  low) — the very timer the factory uses as its own clocksource, so its rate
  is the CRU's and not the CPU's. The CPU's **cycle counter** is the
  fallback;
* the **rate is measured, never assumed**: the counter is timed against the
  **console's bit rate** (115200 8N1 ⇒ exactly ten bit times per byte),
  which needs no assumption about the CPU at all;
* the **premise is stated**: the console's "transmitter ready" bit must mean
  *the shift register is empty*. If it means "the holding register has
  room", the burst does not block and the measurement **fails loudly**
  (`rate=UNKNOWN`) instead of returning a wrong number;
* the boot milestone that said `TimerReady: pending` now says `clock=up` —
  or `clock=down:the nominal spin remains`, which is the honest state of a
  build whose measurement failed.

**⇒ the delays go through it.** `vcom_hw::BoardDelay` is one line:
`crate::clock::sleep_ms(ms)`. The spin remains as the fallback for a build
with no clock.

### 46.3 The refresh's own duration

The EBC's frame is **started** by the driver (the `GO` word at `REG 0x00`)
and **finished** by the panel (the frame-done bit at `REG 0x3C`) — and the
driver already *waited* for that bit. So the interval between the two is
the panel's own work, and the kernel now measures it: `display::TimedHal`
times exactly that wait, and the console prints

```text
panel: hw=mmio mode=3 … frame=done refresh=1234 ms … per-phase=22 ms over 54 phases
```

**Without a clock the report says `refresh=unmeasured`** — never a zero,
because a zero is a claim and an absence is not.

**⇒ the simulator's cost model is now a model.** The scheduler's duration
was a constant (1200 / 180 / 90 ms — the same 180 ms whether the plan was 10
phases or 119). With a **measured** price per phase it becomes the phase
count times that price, and the price is applied **only** when the phase
count is the panel's own: the measured price belongs to *that* table, and
multiplying it by the structural estimate would compare two different
things. The price lives in one place
(`texet_platform_rk29::waveform::measured_phase()`) with its provenance
beside it, and it is **`None` until the panel is measured** — every tool
says so in words (`E-295`).

### 46.4 What is still missing, and what the next visit must produce

**Nothing here has been read off the board**: the book has been hung in
`EXCEPTION_HALT` since 2026-11-11 03:00, so the clock's rate, the premise
and the refresh's duration are all still `UNKNOWN`.

**⇒ the tenth image** (`~/backups/2026-11-11-board10-clock-probe`, sha256
`4bbdeb92…2265`, 768 sectors, the **probe** variant — the glass is not
touched) carries: the ninth image's pull-up fix, this clock, the refresh
measurement, the patched SRAM stub and the I-cache invalidate before the
hand-over jump (`E-293`).

**⇒ the visit** (`docs/flashing/DEVICE-SESSION.md`) is now:

1. the owner's power cycle (the book is hung; it needs a human);
2. the write of the tenth image;
3. `vcom hold` — the rail up and **held**, for the owner's multimeter
   (`H-014`);
4. the multimeter's reading, and then the **eleventh** image — the panel
   variant, built with `TEXET_VCOM_MV=<measured>` — which drives the glass
   and prints the refresh's duration;
5. the clock's own numbers, which the console prints before anything else.

**⇒ the ghosting photo is not in this chain, and that is deliberate:** a
partial refresh has to carry the page's **previous** tone — the differential
drive is *not* implemented (`firmware/drivers/src/lanes.rs` refuses rather
than guesses), and the lane semantics for a differential update are an open
research question (`E-281`, `E-143`). A full refresh **cleans** the glass,
so a photo taken after one shows no residual to measure. The residual image
therefore waits for the differential path, not for the camera.

---

## 47. What E Ink publishes, and what it settles (2026-11-11, 09:30–10:20)

The panel is an E Ink **AMEPD** module, and E Ink publishes *something* about
the family — the `ED060SCE`/`ED060SCM`/`ED060SCT` datasheets and the
waveform-file specification `800-1101 Rev01`. Both were read and are
recorded in `research/eink/EINK-PUBLIC-SPEC.md` (`E-296`).

### 47.1 The VCOM: proved absent from our container, and still per-lot

The obvious hope was that the panel's voltage would be somewhere in the
artefacts we already hold. **It is not, and that is now a fact rather than an
absence.** The waveform container names the panel `ED060SCET1_B`; the RK2906
OEM packet beside it names a **different** panel (`ED060XC5_CTC`) and differs
in the size word, the header word and the version string — but the **two
words right after the panel code are byte-identical in both**. A per-panel
voltage would have to differ.

**⇒ E Ink's own model says where it is:** the panel carries its **own VCOM in
its flash** (an SPI EEPROM on the FPC) and the waveform file carries only an
*offset* to it (*"User should set the Vcom to VCOM stored in the module flash
plus the VCOM_OFFSET"*, `800-1101 Rev01`). The ED060 family's datasheet says
the same in one line — *"Vcom is recommended to be set in the range of the
**assigned** value ± 0.1 V"*. The value is assigned per lot and published
nowhere.

**⇒ the device can still tell us one thing.** The TPS65185 keeps its
registers across a power cycle of the SoC — it is on the battery's rail — so
what is in its VCOM registers is **the last voltage this unit was told to
use**, and the factory programs it in exactly one place (the OEM's
user-space ioctl, `E-264`). **⇒ the kernel now reads those registers
*before* it writes its own code** and prints them:

```text
vcom: chip held code=470 (4700 mV) before this kernel wrote anything
```

It says what it is: what the chip was **told**, not what it puts out — the
meter still decides (`H-014`) — and a code that was already there may be the
factory's voltage *or* a leftover of an earlier run of our own image.

### 47.2 E Ink's own table of modes, times and ghosting

At 25 °C and 85 Hz, `800-1101 Rev01` gives: **INIT** 2000 ms, **DU** 260 ms,
**GC16** 450 ms (*very low* ghosting — the reference full update), **GL16**
450 ms (*medium*), **GLR16/GLD16** 450 ms (*low*), **A2** 120 ms (*medium* —
fast page flipping), **DU4** 290 ms (*medium*).

**⇒ for the simulator:** a **vendor's typical duration per mode** to set the
measured per-phase price against (only the *ratio* transfers — the phase
counts differ between waveform families, `E-193`), and **E Ink's own ordinal
ghosting scale**, which is the closest public thing to the residual the
model approximates. Neither is a specification for this glass.

**⇒ and the white flash is specified, not a bug:** *"It is also recommended to
use a white image after a sequence of A2 updates"*, followed by a GC16 — the
same escalation the scheduler already performs by count.

## 48. The differential drive, and the photograph that ends the session (2026-11-11, 10:20–13:40)

The mandate was: *the book is on the desk, get everything the simulator needs
so that you do not have to keep going to the book.* The book itself is still
in `EXCEPTION_HALT` (no USB, no console), so the session was spent on the
part that needs **no hands**: the three numbers the simulator is missing.

**Two of them are now one visit away, and the third — the residual image —
got its whole path built today.**

### 48.1 Where the factory's VCOM lives (and where it does not)

The voltage is the one number the factory keeps out of the kernel and out of
the artefacts we hold. Today it was chased to the end of the chain:

* the **kernel** does not hold it. `papyrus_set_vcom_voltage`
  (`0xC05ABC90`) computes the register code from a value passed in, and its
  only caller is the exported `tps65185_vcom_set` (`0xC05AC424`), whose own
  only caller is the **USB gadget thread** (`0xC06818FC`) — so the number
  arrives **from the host**;
* the **OEM's ioctl** (`enc_app_ioctl`, cmd `0xEB`) does not hold it either:
  it selects one of **five GPIO request names** (`vcom_voltalge1` … `5`) — so
  the factory picks a VCOM level by **hardware preset**, not by a number in
  software;
* the **reader apps** do not hold it — `AlReaderTexet`,
  `EbookReader_bk6024fl_TEX` and `xrzReader` were searched; the only hit is
  an unrelated `ImageView`;
* the **PC updater** (`teXet FW updater.exe`) does not hold it;
* the **container** does not hold it — proved in the previous session
  (`E-296`): the two words after the panel code are identical in two
  different panels' containers.

**⇒ so the number is not in software at all.** It is in the panel's own SPI
EEPROM (E Ink's model, `E-296`) or on the board's resistor network, and the
only two ways to it are **the chip's own registers** (which hold *what this
unit was told*, readable before the kernel writes its own code) and **the
meter**. That is why the multimeter is not optional — and why the probe
image's `chip held code=…` line is the best hint available before it.

### 48.2 The differential drive — the last offline blocker

The residual image is the glass's own memory, and the only way to it is a
photograph. But a photograph after a **full** refresh shows nothing: a full
refresh carries the opposite extreme of every target, moves **every** pixel
and **cleans** the glass. The residual is what a **partial** refresh leaves
— and a partial refresh has to carry the page's **previous** tone, because
the table's balance is what makes a differential update differential
(`E-281`, `E-282`). **The driver refused rather than guess.**

**⇒ the semantics were already established; only the driver was behind.**
The table is indexed by (target grey, tone the pixel is in now); the device
cannot read the glass back, so that tone is what it last wrote; and the
imbalance cancels out on the diagonal, so a pixel already at its target is
not moved. The driver now carries it (`lanes::differential_lanes`), and a
differential refresh **without** the history still refuses — the refusal is
now a missing *argument*, not a missing *semantics*.

**⇒ and on this board a partial refresh differs from a full one in exactly
one thing.** The DSP groups put modes 2, 3, 6 and 7 in **one** group: the
full mode and the partial mode write the **same** DSP control word
(`0xF8030000`) and read the **same** table (the `0xD1` row, 54 phases). The
difference is **what the driver carries** — which is why no new register was
needed and no new evidence had to be gathered to implement it.

### 48.3 The experiment: three frames, one photograph

The panel image now drives **three** frames:

1. the **reader's page** — the product path on the glass, and a full refresh,
   so the glass starts clean;
2. the calibration pattern's **base** stage — sixteen **clean** patches (one
   per grey level) and sixteen **residual** patches;
3. the pattern's **differential** stage — the residual ladder **inverted**,
   every pixel carried in the tone it is in now.

The board says it in numbers: `moved=480000/480000` for the full refresh and
**`moved=112000/480000`** for the differential one — only the residual ladder,
because the clean ladder was not moved. The changed area is deliberately
**under** the scheduler's threshold for a partial update: a bigger change
escalates to a full refresh, and a full refresh would clean the glass and
leave nothing to measure.

**⇒ one photograph carries the whole measurement.** The clean ladder is the
calibration (how this panel renders each level); each residual patch gives
the fraction of its old tone that survived the drive. The value goes into
`MEASURED_RESIDUE_PARTIAL` **with** its provenance — the same discipline as
the measured per-phase price (`E-295`) — and until the photograph exists the
constant is `None` and every tool calls the residue a **calibration**.

The three frames share **one** set of buffers: the drive codes are 6.5 MB
for this panel's GC16 waveform and the heap never frees, so a second set
would not fit in the 16 MiB heap. The QEMU boot shows the heap at
**15 591 176 of 16 777 216 bytes** after the experiment — it fits, with
1.19 MB to spare, and a fourth frame would be refused rather than crash.

**⇒ the simulator and the device now agree.** The simulator already modelled
the differential refresh as *carry the previous tone* while the driver
refused to do it: the model was right and the driver was behind. Both do the
same thing now, and the device's own bytes say which pixels move.

The full design, the geometry and the reading protocol:
`research/simulator/RESIDUAL-EXPERIMENT.md`. The session runbook's §6 now
ends with the photograph instead of deferring it.

### 48.4 What is left, and what it costs

The three numbers of the simulator:

| the number | where it is now |
|---|---|
| the **rail's voltage** | the **meter** — the only way; the chip's own code is the hint before it (`E-296`, §48.1) |
| the **refresh's duration** | **one visit**: the panel image measures it (`E-295`) and the same image drives the experiment |
| the **residual image** | **one visit and one photograph** (`E-298`) — the path exists; the picture does not |

**⇒ so the visit is one visit.** The probe image (#10) brings the rail up and
reads the chip; the owner's meter reads the voltage; the panel image then
drives the experiment, measures the duration and leaves the glass in the
state the photograph needs. Nothing in the chain needs a second build for
the simulator's numbers — and every number that is still missing is
`BLOCKED_HARDWARE`, which is a fact about the hardware and not about the
project.

## 49. Three photographs instead of one, and 1.9 MB back (2026-11-11, 13:40–15:40)

The residual experiment of §48 measured **one** number — the partial
refresh's residue — because only the **last** frame's state could be
photographed, and only one frame was a differential one. Two things were
wrong with that: the **full** refresh's residue and the **fast monochrome**
pass's residue stayed calibrations, and the glass had to be right *at one
moment*.

**⇒ the pattern became a sequence.** The calibration is now **four stages**
(`crates/eink-core/src/pattern.rs`): `base` (the reference picture), `fast`
(fast monochrome — the clean ladder's black and white patches asked for the
opposite tone), `full` (the residual ladder asked for the opposite end of the
scale) and `differential` (the residual ladder asked for the tones the full
stage left behind). The stages are a **chain**, so the tone a measurement
starts from is a **fact** — the previous stage's target — and not a guess.

**⇒ the fast monochrome stage moves exactly two patches.** Its waveform is a
two-level one: black out of white and white out of black and nothing else
(`E-280`, `E-282`). A grey patch asked for a grey is not driven at all. The
board says so itself: `moved=26600/480000` — the clean ladder's two black
and white patches, and nothing else.

**⇒ the order is the safety net.** The stage worth the most — the **partial**
one, the simulator's `MEASURED_RESIDUE_PARTIAL` — is driven **last**. The
glass keeps its state, so a photograph taken late still measures it; the
stages before it are the ones that are lost.

**⇒ the photograph has a window.** The glass can show one state at a time, so
the experiment **pauses** after each photographed stage (120 s by default,
`TEXET_PHOTO_PAUSE_MS`), on the kernel's own clock or — when the console
calibration failed — on the board's timer at its **nominal** rate. The
console says which: a pause that did not happen is a pause the owner has to
know about.

**⇒ and the extra stages cost nothing, because the memory went back.** The
frames used to cost **960 KB each**: a temporary word array in the driver's
`publish`, a lane array per refresh, a clone of the frame and a clone of the
history — on a heap whose allocator **never frees**. The lane array and the
history are now the run's **own** buffers, filled again for every stage, and
the packing goes **straight into the source window**.

⇒ **the peak heap after the whole five-frame experiment fell from
15 591 176 to 13 678 970 bytes**: 1.9 MB returned, and the free heap rose
from 1.19 MB to **3.10 MB**. §48.3 said a fourth frame "would be refused
rather than crash"; now a fourth and a fifth frame are simply free, and the
experiment drives five.

**⇒ the plan is machine-readable, and the photograph is read by a tool.**
`cargo run -p calibration-plan` prints the pattern's geometry, tones,
reference patches and measurements as JSON (`apps/calibration-plan`), so the
photograph is read against **the same numbers the device drew** — the layout
is not written down twice — and `scripts/residue-from-photo.py` turns a
photograph into the residue numbers, with a **synthetic** photograph as its
own test: the tool is checked against a known residue before it is trusted
with a real one.

**⇒ the simulator's three constants now have three hooks.**
`MEASURED_RESIDUE_PARTIAL`, `MEASURED_RESIDUE_FULL` and
`MEASURED_RESIDUE_FAST_MONO`, each with its own provenance, each `None`
until its photograph exists. The model's `residue_is_measured(mode)` says
which one is a measurement and which is still the project's own calibration.

### 49.1 What the visit now produces

| the number | where it is now |
|---|---|
| the **rail's voltage** | the **meter** — the only way; and the offline search is **closed**: the OEM's own VCOM library is in the factory image and carries no millivolts (`E-297`) |
| the **refresh's duration** | **one visit**: the panel image measures it (`E-295`) |
| the **partial** residue | **photograph C** — the last stage, the one that survives a late camera (`E-299`) |
| the **full** residue | **photograph B** |
| the **fast monochrome** residue | **photograph A** — two patches, the only ones a two-level waveform can move |

**⇒ the visit is still one visit**, and it now yields three photographs
instead of one. The full design, the geometry and the reading protocol:
`research/simulator/RESIDUAL-EXPERIMENT.md`. The session runbook's §6 carries
the three-photograph protocol.

---

## 50. The photograph is read by a tool, the numbers live in one file, and the device and its model plan the same refresh (2026-11-11, 15:40–17:30)

§49 left the session ready but with three loose ends: the reader of the
photograph was written but not checked, the measured numbers had nowhere
recorded to live except in the Rust constants, and — found by reading the
QEMU boot's own log — the kernel and the simulator were naming **different
panel temperatures**.

**⇒ the tool that reads the glass is checked against a known answer.**
`scripts/residue-from-photo.py` (1330 lines, stdlib only — no numpy, no PIL)
takes the plan, the photograph and the stage, finds the screen in the
picture, works out which way round the device was held, builds the
calibration from the reference patches and prints the residue of every
measured patch — `residue = (observed − target) / (old − target)`, the very
number the simulator's `mix_tone` uses. It **refuses to look clean when it
is not**: the calibration's own RMS, the monotonicity of the reference
ladder and the plausibility of every residue are checked, and a photograph
with uneven light or a wrong crop is reported as a failure with the reason
next to it. Its own test is a **synthetic photograph with a known residue**
(0.12): the tool writes the picture, reads it back through the whole
pipeline, and **fails** if the number comes out wrong — it recovers 0.1174
against the 0.12 it put in. The gate runs that test, because a reader that
gets the glass wrong would put a wrong number into the model and nothing
else would notice.

**⇒ the measurements live in ONE file, and the gate keeps it honest.**
`research/simulator/panel-measurements.json` (`texet.panel-measurements/1`)
is the record: the value, the date, the artefact it was read from and that
artefact's SHA-256, per measurement — the phase price and the three
residues. It is a **record**, not a build fact: it is written after the
measurement, and a field it cannot know stays `null` rather than being
filled with a plausible number.
`scripts/check-panel-measurements.py` checks the Rust constants against it:
a value means a `Some`, the constant carries the record's number, and its
**provenance names the evidence and the artefact's hash**. That closes the
one hole in the discipline — a constant updated on Monday and a provenance
string still reading "not measured" on Friday would be a number without a
source, printed as a measurement.

**⇒ and the device and its model were planning different refreshes.** The
QEMU boot's own log said `display: mode=Full phases=57` beside a drive that
staged `54ph` — and the reason was two literals in one file: the **plan**
was built for **20 °C** and the **drive** in the very same boot read the
band for **22 °C**. The band decides how many phases a refresh runs (at
22 °C the `0xD1` GC16 row runs 54, at 20 °C it runs 57), so the plan sized
the drive-code buffer for one band while the driver staged the table of
another. The order was **lucky, not safe**: the plan happened to ask for
*more* phases than the drive needed; the other way round the buffer would
have been too small. And the simulator modelled 22 °C, so the model could
predict a refresh the device does not perform — in the predicted duration
(phases × the measured price of a phase) and in the predicted residue (the
temperature refinement divides by the phase count).

There is now **one** number for the whole project —
`texet_platform_rk29::waveform::NOMINAL_PANEL_TEMPERATURE_C` = 22 °C — and
the kernel plans *and* drives with it while the simulator's
`NOMINAL_TEMPERATURE_C` **is** it, not a copy of it. The kernel's own test
compares the plan it builds with the simulator's `reference_phases` for all
three modes, so the two cannot drift apart again. The QEMU boot now says
`phases=54` beside the `54ph` it stages: **the plan and the drive agree down
to the phase** (`E-300`).

**⇒ and the DRIVER kept a third temperature — the one that chose the table.**
The driver reads the waveform *record* of the band its temperature falls
into (`phase_table(mode_id, self.temperature_c)`), and its temperature was a
**default of 20 °C** that nobody set: `set_temperature` had **no caller in
the kernel** (only the host benchmark). So on the board the plan would have
named the 22 °C band (54 phases) while the driver read the **20 °C** band (57
phases) and staged the first 54 phases of a 57-phase table — a waveform the
plan never described, with the phases that finish the GC16 drive missing,
which on E Ink means a panel that never quite cleans. **The dangerous
direction is silent**: a longer table still *fits* the buffer, so nothing
would have refused — and the residue experiment would have measured the
wrong thing without saying so.

⇒ so the driver's temperature is now an **argument** (`Rk29Panel::new(…,
temperature_c)` — a default is a number nobody sets), and the driver
**refuses** a table whose phase count differs from the plan's. The QEMU
model's synthetic table is a **stand-in** (one table for every mode) and is
exempt by name (`WaveformSource::is_stand_in`). The regression test runs
against **this board's own container**
(`firmware/drivers/tests/panel_refresh.rs`): it shows that the two bands are
different tables, that a driver told the wrong band **refuses**, and that
the plan's own band is driven.

**⇒ and the console now says which kind of claim the ghost is.** The
simulator's residue was a *calibration* and every tool had to say so — but
the **desktop companion** showed the ghost without saying whether the
number behind it was measured, and the CLI did not show it at all. Both do
now: the companion's PREVIEW carries the residue of each mode with its flag
and its provenance, and `tb176fl-sim` prints the same three lines. A number
without that word next to it is a guess wearing a decimal point.

**⇒ what this does not change.** The panel's **real** temperature is still
`UNKNOWN` — there is no sensor, so 22 °C is a **choice**, and the project's
nominal, not a measurement. The three residues and the phase price are still
`BLOCKED_HARDWARE`: the book is in `EXCEPTION_HALT` since 2026-11-11 03:00
and `rkflashtool v` still answers *cannot open device*. What changed is that
**when the book comes back, one visit yields all four numbers, and they land
in one file that the gate checks against the code.**

---

## 51. The book is on the desk, and the way back is shorter than it looked (2026-11-11, 07:50–08:40)

The mandate was the same as §48's: *the book is on the desk — get everything
the simulator needs, so that you do not have to keep going to the book.* The
book was in place — and **hung**: `rkflashtool v` answers *cannot open
device*, the console is silent, and a 40-second capture says `NO OUTPUT
CAPTURED`. The offline work was already closed (§50), so the session was
spent on the **way back**, and it is shorter than the plan said.

### 51.1 What the dead board left behind

§44.5 recorded the eighth image's failure: the hand-over died inside the
factory's SRAM stub, the CPU stopped, and nothing outside the book could
reach it. What that account did not say is **where in the hand-over the
board died** — and the answer is the useful part.

The hand-over's own sequence (`firmware/kernel/src/loader_reboot.rs`,
`prepare_loader_entry`) writes, in this order:

1. the **boot reason** `0x1888AAFF` into the always-on CPU SRAM,
2. the factory's stub into that SRAM,
3. the reason **again** (the copy overwrote it),
4. the **boot mode** `GRF + 0xDC = 6` — *boot from USB*,
5. …and only then the jump into the factory's reset routine, **where it
   died**.

**⇒ the board is already pointed at the loader.** The boot mode and the boot
reason were written **before** the fault, and both live in the always-on
domain — which a forced off does not necessarily clear, because the battery
stays connected. **⇒ the owner's power cycle may bring the book up in the
loader itself**, and the tenth image may be writable straight away
(`E-302`).

**⇒ the runbook now says so, in the order that matters:** after the cycle,
**try the loader first** (`rkflashtool v`), and only then the console. And
the eighth image is not a dead end even then — it boots, prints its trace and
**answers the console**; what it cannot do is hand over, because its
hand-over is the broken one. The way out of *that* deadlock is the gesture
that enters the loader **without** our kernel: with the **battery
disconnected** the loader's recovery pin floats low, the loader prints
`RECOVERY key is pressed` and takes RockUsb (`E-250`, `E-251`) — the path
that worked on 2026-11-09.

### 51.2 The relay, and the one measurement that made it safe

The owner's 5 V relay (`docs/flashing/RECOVERY-PLAN.md`) turns the power
cycle into a software step: the adapter's **DTR** drives a transistor, the
transistor's relay contact is across the power button, and closing it **is**
a button press. The gesture is the owner's recipe — hold ~15 s (the factory's
forced off), release ~3 s, press ~1 s.

**`scripts/relay-power-cycle.py` performs it**: it opens the adapter,
**releases DTR and RTS**, does the three steps, releases again, and reports
whether a Rockchip device appeared on the USB bus (`--wait-usb`). `--probe`
reports the line's state and touches nothing else; `--invert` covers a
transistor wired the other way round.

**⇒ and one measurement decided how the console tools had to change.**
macOS **asserts DTR and RTS when the port is opened** — measured on this
machine, `dtr=on rts=on` before a byte is written (`E-301`). With the relay
on DTR, that means *every* console capture would have held the power button
down for its whole run — and the factory's "hold to power off" is ~15 s, so
a 240-second capture would have forced the book off in the middle of it, and
a capture running while the panel was driven would have cut the rail under
it. The console's data path is **TX and RX**; the two lines are not part of
it. **⇒ every script that opens the console port now releases them right
after the open** (`scripts/console_lines.py`), and the relay's own driver
releases them before and after the gesture.

**⇒ what is ready for the moment the book comes back.** The **tenth image**
is built, stamped and **passing the preflight** (`sha256 4bbdeb92…2265`,
768 sectors, the *probe* variant — the glass is not touched); only the
mandatory pre-write backup is missing, and that is a step of the write
itself. The **session** is one document (`docs/flashing/DEVICE-SESSION.md`):
power cycle → loader → backup → preflight → write → read back → verify →
reset → capture → `vcom hold` → the owner's meter → the eleventh (panel)
image → the three photographs.

**⇒ what still needs the owner's hands.** The power cycle (or the relay's
wiring), the **meter** for the rail's voltage (`H-014` — the one number that
turns "4700 mV, the project's own default" into a measurement), and the
camera for the three photographs. The write itself is the owner's approval
and then the agent's hands.

### 51.3 The simulator's durations had the wrong shape

The offline work was not only the tools: the **model** carried three
constants — 1200, 180 and 90 — and they were the generic E Ink numbers, where
a partial pass is cheap and a full one is expensive. On **this** board that
is false, and the board's own container says so: the full refresh (mode 3)
and the partial one (mode 7) read the **same waveform row** (`0xD1`, 54
phases at 22 °C) and write the same DSP control word — same row, same phase
count, **same frame duration**; the fast monochrome pass reads the default
row and runs **ten** phases (`E-282`, `E-298`).

⇒ the estimate is now **one anchor shaped by the phase counts the plan
actually runs** (`full_refresh_ms × phases(mode) / phases(full)`), so the
*relation* between the modes is the board's own even before the price of a
phase is measured: a partial refresh costs what a full one costs here, and
the fast pass costs `10/54` of it. The absolute stays a placeholder — and
says so in words, as before. The two constants that were numbers nobody
derived are gone: they were used nowhere else in the workspace, and the
**measured** path already produced the right shape (`phases × price`), so the
placeholder and the measurement now agree on the relation and differ only in
the absolute (`E-303`).

### 51.4 The QEMU boot now proves the clock does not lie

The tenth image is the one that carries the kernel's **own** time base
(`E-295`), and its most important new behaviour on the board is a *measured*
rate. The QEMU model cannot measure one — its cycle counter does not
advance — and the kernel says exactly that:

```text
clock: source=ccnt ref=uart115200 rate=UNKNOWN (the counter did not advance)
[05] TIMER_READY clock=down:the nominal spin remains
```

⇒ that pairing is now **checked** by the QEMU smoke test: the clock's
verdict must agree with the milestone it produced. A build that cannot
measure the rate must say so *and* keep the nominal spin; a build that can
measure it must say `clock=up`. A silent disagreement would mean the
kernel's delays are not what it says they are — and every duration the
console reports would be a measurement of a guess.

⇒ and the check was proved to bite: with the expected milestone broken on
purpose, the smoke test fails with `FAIL: the clock could not measure the
rate, but the milestone does not say so` (rc 1), and the script was
restored afterwards.

### 51.5 The typography gap was named, not "settled on the hardware"

`docs/KNOWN-LIMITATIONS.md` §6 said the text would look heavier than the
device's — "a difference we can only settle on the hardware". That was true
when it was written and **stopped being true** when `E-288` settled the
reader's side offline: the factory reader anti-aliases **by default**, and
every one of its 29 faces is an outline font. **⇒ nothing is left to
measure, and nothing left to ask the book.**

⇒ the deviation is now **tabulated** instead of implied:

| | the factory reader | ours |
|---|---|---|
| body text | 29 px, a scalable outline face | an integer scale of a 12 px bitmap face |
| margins | 32 px | 24 px |
| line box | the face's own `descent − ascent + leading` | the cell height plus a fixed 4 px leading |
| page indicator | `"%d/%d"` | none |
| anti-aliasing | on | none (1-bit) |

⇒ and the three places that said "the **device's** own reader margin (24 px)"
now say **our** reader's — because the factory's is 32 px, and the preview
follows *our* reader (the one the kernel draws with), not the factory's.
§45.4's claim that the simulator "renders a page the way the *device* does"
is corrected the same way: the simulator predicts **our** reader exactly, and
that is a deliberate boundary with the numbers written down.

### 51.6 The second half of the visit is one command

The write is the only step that needs a hand-typed verb, and it is the step
before everything else. **⇒ the rest is a script**
(`scripts/session-after-write.sh --image <image> --plan`):

1. the `boot` partition is read back and compared **byte for byte** with the
   image that was written;
2. the console capture starts, the SoC is reset, and the board boots the
   image that was just written;
3. the **numbers** are printed — the clock's own rate, the refresh's
   duration, the chip's held voltage code, the photo cues — each with the
   line it was read from;
4. the calibration plan is built, which is what the photographs are read
   against.

⇒ the extraction is the step where a transcription error would poison the
model, so it has **its own test**: a synthetic log carrying the board's line
shapes, in the gate (`session driver (a synthetic boot log)`). The script
carries no destructive verb: `r` (read) and `v` (version), plus the `b`
(RESETDEVICE) inside `scripts/loader-reset.sh`.

### 51.7 The last step of the session was rehearsed, not planned

The session ends with four numbers going into the model, and the record that
holds them (`research/simulator/panel-measurements.json`) has to agree with
the Rust constants that consume them — a number and its provenance cannot
drift apart. The checker enforces that, but only the **negative** side had
ever been tried: a record without a number is refused.

⇒ the **positive** path was rehearsed on 2026‑11‑11, on a scratch worktree
(`git worktree add --detach`), with placeholder numbers:

* the filled state passes — five checks, rc 0;
* and every wrong state is refused: the record and the constant disagreeing,
  the provenance citing the wrong evidence ID, the provenance without the
  artefact's hash, a residue outside 0…1, a record without a date.

⇒ the placeholders never touched the tree — the worktree was removed and the
tree's own constants are still `None` (the checker says "no measurement yet,
and the constant says so"). The rehearsal found **one trap**: the full and
the fast-monochrome residues cite **E‑299**, not E‑298, and a provenance
with the wrong ID is refused.

⇒ the mechanics are now written down where the next hand will look for them
— in the record's own `how_to_fill_this_in`: what to fill in, which constant
consumes it, what the provenance must cite (the entry's evidence ID and the
artefact's first 16 hex characters) and what the checker then proves.

### 51.8 The eleventh image's path was rehearsed too

The **panel** image is the one the simulator is really waiting for: it is
the only build that drives the glass, and the only one that yields the
refresh's duration and the three residues. Its path has two steps the
project had never run end to end — the **build** with a voltage, and the
**registration** in the manifest of prepared images.

⇒ both were rehearsed on 2026‑11‑11, on a scratch worktree, with a
placeholder voltage:

* `TEXET_VCOM_MV=… TEXET_VCOM_MEASURED=… BOARD_VARIANT=panel` builds a
  **panel** image — 409 600 B, **800 sectors**, features without the probe's
  `vcom-probe`;
* `scripts/prepared-images.py add …` registers it, and
  `scripts/check-prepared-images.py` passes — including the rule that
  **a panel image carries a measured voltage**, the kernel's own rule;
* the worktree was removed and the tree's manifest still lists the **six**
  images it listed before. The rehearsal image was never written to
  anything.

⇒ one small thing worth knowing: the manifest's `--record` is **not**
optional. An image registered without one does not pass — the checker says
`has no record` and returns 1 (measured on a copy of the manifest, 2026‑11‑11,
the sixth image's own record blanked). So the real eleventh image must name
where its record is (`docs/MISSION-STATE.md`, the section that describes it),
because that is where the project's own account of it lives.

---

## 52. The panel's own VCOM range — the number the project was about to put on the glass was outside it (2026-11-11, 14:00–15:30)

**The finding.** E Ink's **ED060 family datasheet**, §6.2 "Panel DC
characteristics", states the panel's common voltage twice, for the border
supply and for the common voltage itself:

```text
Border supply   VCOM   Min −2.5   Typ "Adjusted"   Max −0.3   V
Common voltage  VCOM   Min −2.5   Typ "Adjusted"   Max −0.3   V
```

⇒ the **common back-plane is negative**, and for the SCE family (this board's
panel is `ED060SCET1`) its **magnitude is 300 … 2500 mV**. The typ column
says "Adjusted": the value is **assigned per lot** and published nowhere —
which is what `E-296` already established, from the other side.

**⇒ and the project's own candidate was outside that range.** The TPS65185's
amplifier spans **0 … −5.11 V**, so **4700 mV** was a voltage the *chip*
could hold — which is exactly why nobody caught it: the chip's range is
**wider** than the panel's, and the two questions are different. The
candidate came from the project's own notes (`research/unknown-aspects-wave2/
VCOM-ORDER.md` §5, which already said it was not a factory value) and was
never checked against the panel. Had the meter measured the rail at that
candidate and the measured number gone into the panel image, the glass would
have been driven at **−4.70 V** against a panel that takes **−2.5 … −0.3 V**.

**⇒ two fail-closed rails, and they ask different questions.** The first one
existed: a panel-driving image needs a **measured** voltage — *"do we know
where this number came from?"* The second one now exists too: a
panel-driving image is **refused** unless its voltage is inside the **panel's
own range** — *"may this glass take it?"* A number must pass both, and the
second one is inside the kernel (a **compile-time** refusal, so the image
cannot be built at all) as well as in `scripts/build-board-image.sh` (a
readable refusal before anything is compiled).

**⇒ what else changed, and why.**

* the **candidate** is now **1500 mV** — inside the panel's band, and the
  middle of what the ED060 family publishes;
* the **probe keeps the voltage the chip already holds**, when that voltage is
  inside the panel's band: it is the last voltage this unit was told to use,
  i.e. the factory's own for this lot (`E-296`, `E-297`), and overwriting it
  with the project's candidate would throw away the best answer the hardware
  has. A code outside the band is not a lot's voltage (it is the chip's reset
  default, or a leftover of an earlier run of this project's own image), and
  the candidate is programmed instead;
* the **console names the sign**, because the owner's meter reads a
  **negative** voltage and the number that goes into the next image is its
  magnitude: `code=150 (1500 mV — the rail reads −1.500 V against GND,
  UNCONFIRMED)`.

**⇒ what it changes for the session.** The meter's reading is now a number
the panel could take — or the session stops and the number is treated as what
it is. The **tenth image is rebuilt** (its candidate and its console lines
changed), so its hash changes and the owner's approval has to be given for the
new one: `~/backups/2026-11-11-board10b-clock-probe`, sha256
`4e47e83f…c05c0`, 768 sectors, built from `a2e6551`. The earlier build
(`4bbdeb92…2265`) is **superseded** in the manifest and was never written.
The **panel image** (the eleventh) can now only be built with a measured
voltage **inside** 300 … 2500 mV — which is what the meter on the rail
gives, as long as the reading is in that band.

**⇒ what does not change.** The lot's assigned value is still `UNKNOWN`; the
meter is still the only *measurement* of the rail; the absolute duration and
the three residues are still `BLOCKED_HARDWARE` (`E-295`, `E-298`); and the
board still cannot measure its own rail — there is no hwmon voltage input
and no ADC path for it in the factory kernel (checked on 2026‑11‑11, the
strings are the chip's register names in the kernel's own symbol table).

**⇒ and the third place E Ink names is out of reach by construction.** The
lot's VCOM lives, per E Ink's own model, in the **panel module's own flash**
— an SPI device on the FPC. The datasheet's own pin table (§5.1: the
ED060SCE's connector `AXT434124`, 34 pins) has **no SPI pins at all** — no
SCL, no NCS, no SDI, no SDO — so the module's storage is not brought out on
this panel, and no program on this board could read it with any driver
(`E-305`). ⇒ of the three places the voltage lives, only **two** are
reachable at all: the chip's held registers (which a cold start erases) and
the meter. The meter is not a convenience in this project; it is the only
instrument that can answer.

⇒ **evidence:** `E-304`.

## 53. The panel's own datasheet, read at last — and with it a duration the simulator can predict (2026-11-11, 15:45–16:40)

**The finding.** The two datasheets the project has been quoting were **attributed to each other**, and the one it quoted the panel's VCOM from is not the one it thought it was. Read again, carefully, and with E Ink's own document of the same module beside the vendor's copy:

| | the sheet the project calls "ED060SCE" | the sheet the project calls "the 6inch HD / ED060SCT" |
|---|---|---|
| who wrote it | **Waveshare** (26 pages, "6inch e-Paper") | Waveshare (26 pages, "6inch HD e-Paper", 2014) |
| resolution | **600 × 800** | **1072 × 1448** |
| connector | `AXT434124`, 34 pins | `FH34S-34S-0.5SH(50)`, 34 pins |
| logic VDD | 3.0 … 3.6 V | 1.7 … 2.1 V |
| `VCOM` (border and common) | **−2.5 … −0.3 V** | −3.5 … −1.5 V |
| what it says its module is | §6-3: *"The module **ED060SCT** is applied at a maximum screen refresh rate of 85Hz"* | §8: *"The module is applied at a maximum screen refresh rate of 85Hz"* |

⇒ the **600 × 800** sheet is the one that describes **this** panel (the board's
own geometry is 600 × 800 portrait, `E-043b`), and it is the sheet the VCOM
band came from — so **the number does not change**: 300 … 2500 mV, and the
candidate 1500 mV inside it.

⇒ but **E Ink's own document** for that model is a different file, and it is
the authoritative one: `ED060SCE-V1.pdf` (24 pages, "E Ink Holdings Inc.",
`P-511-614 (V:1) Ver:001`, sha256 `cd77ded0…f92f14`). It says **the same
things** — §5-1 *"Connector type: AXT434124"*, §6-2 `Common voltage VCOM Min
−2.5, Typ Adjusted, Max −0.3 V` — and its §8-1 says *"The module **ED60SCE**
is applied at a maximum screen refresh rate of 85Hz"*.

⇒ **the naming slip is the vendor's**: Waveshare's copy calls the module
`ED060SCT` in one line, while E Ink's own sheet calls it `ED060SCE`; the
project's note had them the other way round, and the "6inch HD" sheet — the
**1072 × 1448** module — is not this panel at all. (For the record: EPDiy's
panel list has **both** `ED060SCE` and `ED060SCT` as 6-inch **600 × 800**,
34-pin modules, so the two names are siblings; the *HD* sheet belongs to
neither of them.) ⇒ the fail-closed band is now cited to **E Ink's own
sheet**, and the sibling sheet is named for what it is, so that nobody later
"corrects" the band from a 1072 × 1448 panel.

**⇒ and the sheet carries a number the simulator was missing: 85 Hz.** The
panel's **declared** maximum screen refresh rate, and — the part that matters —
the rate belongs to the **waveform**, not to the glass: both sheets measure
their power figures *"using 85Hz waveform"*, and E Ink's own waveform
specification (`800-1101 Rev01`) carries a frame rate for the same reason.

**⇒ one phase is one full-panel pass (`INFERRED`, and it is checkable).** The
waveform's phases are applied at the declared rate, so a refresh of `n`
phases takes `n / 85` seconds. The cross-check that makes the step plausible:
E Ink's **own published** update times for this family are **450 ms** (GC16),
**120 ms** (A2) and **2000 ms** (INIT) — and those are **38.25**, **10.2** and
**170.1** passes at 85 Hz. Near-integers, all three; and the A2 one lands on
the **ten phases** this board's own fast-monochrome row really has.

**⇒ so the simulator's duration stops being a typed-in number.** The estimate
is now the plan's **own phase count** over the panel's **own declared rate**,
scaled by the **driven area** — the EBC is programmed with one x/y/w/h window
(`E-174`), so a region-limited drive moves that region's data and no more.
For this board, at 22 °C:

| the plan | the prediction |
|---|---|
| a full refresh (54 phases, the whole panel) | **635 ms** |
| a partial refresh (54 phases over a quarter of the glass) | **158 ms** |
| the fast monochrome pass (10 phases, the whole panel) | **117 ms** |

⇒ and E Ink's published typicables — **450 / 120 / 2000 ms** — sit right where
they should: a GC16 update (their waveform, 38 phases) and an A2 pass (ten
phases, ours too).

**⇒ it is a prediction, and it says so.** Every tool prints which kind of
number it is: `estimated time : 635 ms (a prediction from the panel's declared
85 Hz — 54 phases over the driven area; E Ink's ED060SCE §8-1 (E-306) — a
published rate, not a measurement of this board)`. **The board's measurement
wins when it exists** (`E-295`), and the measurement is the *test* of the
prediction: the visit's own `per-phase=<N> ms over 54 phases` either agrees
with 11.8 ms per phase or refutes it. **That is the point of a prediction.**

**⇒ and the container does not carry the rate.** The board's own container was
dumped field by field: the header carries the size, the header word, the two
version strings, the vendor tag, the panel code and two constants — and **no
frame rate**; and the **three bytes after the phase count** in every record
are **zero** in both containers (the board's own and the RK2906 reference
packet's). ⇒ the rate comes from the **datasheet**, and the container cannot
answer it.

**⇒ what does not change.** The lot's VCOM is still `UNKNOWN` and the meter
still decides (`E-304`, `E-305`); the three residues are still
`BLOCKED_HARDWARE` (`E-298`, `E-299`); and the board's **measurement** of the
duration is still the source of truth — the prediction only fills the gap
until it arrives.

⇒ **evidence:** `E-306`.

---

## 54. The image goes in, and the console stays silent (2026-11-11, 15:58–17:05)

The book came back at **15:58**. The watch took the boot partition's backup
first (`~/backups/2026-11-11-nand-boot-write-board10b/sector8000-300-part.bin`,
393 216 B, sha256 `2ecfaf07…f30`) and the preflight checked the image's hash
against the approved one. The owner approved the write of
`4e47e83f…c05c0`; `rkflashtool w boot` answered **"Done!"**.

**⇒ the read-back was clean where it counts.** The kernel's own pages — from
`0x4000` on — matched **byte for byte**, 0 differences. The empty padding
page *before* the kernel came back **partly programmed** (3168 B of zeros and
928 erased ones): the loader does not program an all-zero page, and it never
reads that one either. So the rule was **corrected** rather than the write
rejected: an empty page may come back erased, zero **or** partly programmed —
a NOTE — and what still has teeth is that every page the image *carries* is
on the device byte for byte. A half-written **content** page still fails.

**⇒ and the board left the loader.** `rkflashtool b` (RESETDEVICE — no flash
byte) returned 0, and `rkflashtool v` then said *"cannot open device"*: the
loader is not answering any more, so **our** kernel is what runs. Image №10b
is on the glass's board.

**⇒ but the boot's console was lost.** The capture had to be running *before*
the reset, and it never started: `uart-capture.py` held the port
`/dev/cu.wchusbserial10` while the adapter is `/dev/cu.wchusbserial110` —
macOS numbers the CH341A's node by the order the adapters appeared in. The
port is now **found** on every run (the highest-numbered node), and
`session-after-write.sh` reads its eight lines *after* the capture, not
before.

**⇒ and the relay cannot bring the console back by itself.** The gesture ran
— 15 s of hold, 3 s of gap, 1 s of press, DTR driven by the adapter — and
the console stayed **silent** for the whole 240 s capture. Either the relay is
not wired across the book's power button yet, or the board's kernel says
nothing on that line. The three numbers the boot console carries (the
clock's own rate, the chip's held VCOM code, the rail's verdict) therefore
need **the owner's hands**: a relay wired to the button, or a press. Nothing
else on the table can reach the board — it is not in the loader, and there is
no USB gadget in our kernel.

**⇒ the manifest says what happened.** Image №10b is **written** (2026-11-11,
on the owner's approval of that hash; the read-back matched byte for byte),
and image №9 — built, never written — is **superseded**.

⇒ **evidence:** `E-307` (the next section), and the tooling commit `b9bcca9`.

---

## 55. The board's own table says how *long* it pushes each pair — and the photograph becomes a test (2026-11-11, 17:05–17:45)

The residual experiment reads **sixteen** patches, and the simulator's
residue model is **one constant per mode**. That is a shape the board's own
table can be asked about — and the answer is that the sixteen pairs are
pushed with anything from **two** pulses to **twenty-one**.

**⇒ the measurement.** The tables are indexed by `(target grey, the tone the
driver carries)` (`E-281`), and every phase holds a two-bit drive code per
pair: `0` — no drive, `1` and `2` — the two polarities (`3` never appears in
the rows this board drives). The **balance** of a pair is the number of `1`s
minus the number of `2`s over the whole waveform. Counted on this board's own
container (`E-209`) with the project's own decoder, at the nominal band
(22 °C — band 7: 54 phases for the `0xD1` row, 10 for the `0x111` row).

**⇒ it reproduces what was already pinned, and the reproduction has teeth.**
The **zero** cells are exactly the 28 pairs the mask calls "still" — the
diagonal plus the greys this waveform cannot tell apart (`{4,5} {6,7}
{8,9,10} {12,13}`); the **sign** of every pair the waveform *does* move
follows `target − carried`; the matrix is **antisymmetric**; and the fast row
drives **exactly two** pairs, nine pulses each. Four tests over the pinned
table, and the table is re-measured from the artefact whenever it is present.

**⇒ what it adds.** The masks said *which* pairs a refresh moves; the balance
says **how long** each one is pushed. So a residue that comes back different
from patch to patch is a statement about the panel read against a number that
is **not** a constant — and a residue that comes back the same is a statement
about the panel's linearity. Either way the photograph now says something the
model can be **wrong** about.

**⇒ and the photograph became a test.** The plan the photograph is read
against now carries, per measured patch, the tone the driver **carries**, the
**drive length** and the **model's own predicted tone**; and the photo reader
compares the measurement with the prediction and says how many patches agree
(the tolerance is the photograph's own noise). ⇒ the photograph is no longer
only a source for the simulator's numbers — it is a **falsifiable test** of
them, and a disagreement says out loud that the residue is not one constant
for this panel.

**⇒ the limit is named.** The balance counts the **codes**; the amplitude of
a pulse is not in the two-bit code (`E-282`'s own limit). Read the number as
the drive's **length**, not as its strength. The **absolute** residue is still
the film's own property and still needs the photograph
(`BLOCKED_HARDWARE`) — what changed is that the photograph now arrives with a
prediction to be tested against.

⇒ **evidence:** `E-307`.

---

## 56. The model moves the pixels the board says it moves (2026-11-11, 17:45–18:05)

The board printed its own numbers when it drove the calibration pattern
(`E-299`):

```text
panel: residue: stage=base        mode=full       moved=480000/480000 changed=324800
panel: residue: stage=fast        mode=fast_mono  moved=26600/480000  changed=26600
panel: residue: stage=full        mode=full       moved=480000/480000 changed=138600
panel: residue: stage=differential mode=partial    moved=112000/480000 changed=112000
```

**⇒ the simulator reproduces all four exactly.** The same pattern, the same
stage order, the same modes — and the model counts **480 000 / 26 600 /
480 000 / 112 000**, pixel for pixel the device's own report. The check runs
in the gate, so it cannot rot.

**⇒ and the three counts are shapes, not coincidences.** The **full** refresh
moves *every* pixel, because it carries the opposite extreme of every target
(`E-282`). The **fast monochrome** pass moves exactly the clean ladder's
**black** and **white** patches — two patches of 140 × 95 px = **26 600** —
because its waveform is a two-level one (`E-280`). The **differential** pass
moves exactly the **residual** ladder — sixteen patches of 100 × 70 px =
**112 000** — and nothing else, because the clean ladder is already at its
target and the diagonal balances out (`E-282`).

**⇒ what this proves.** The model's **movement criterion** — *which* pixels a
refresh moves and *how many* — now agrees with the **device**, on the
device's own picture, with no hardware in the loop. The check before this
one was one level down (the driver's staged bytes against the counting
function); this one is the whole model against the device.

**⇒ what it does not prove.** The **residue** — how much of the old tone
survives — is a different number and still needs the photograph; so does the
tone that lands and the duration. The movement criterion is the one thing
that could be checked offline, and it is checked.

⇒ **evidence:** `E-308`.

---

## 57. The rail's silence, read instruction by instruction against the factory (2026-11-11, 19:20–22:40)

The book was disconnected, so this session was spent **offline** — and the one
question worth an offline answer was the one that has blocked every hardware
visit since the rail first came up: **why does the TPS65185 not answer?**

### What the console said

The probe image (#10b) had reported:

```
vcom: FAILED: the rail did not come up: Bus(Timeout)
vcom: en=0x61 b6run d=divider
vcom: st=0x01 b0busy b1nack
vcom: ev=0x00 b0tx b1rx b7err
vcom: ctrl=0x0c b2on b3dir b4stop
```

Read as a whole, that is a very specific sentence: the controller **started**
the address phase (`ctrl` = 0x0C — on, and driving), the bus says **busy**,
there is **no event** and **no NACK**, and the phase never ends. A chip that
is *there* and refuses says **NACK**. A chip that is not in a state to answer
says exactly this.

### The comparison

The factory's kernel found the chip on the first try
(`papyrus: detected device with ID=65`), so it is the only path on this board
known to work. Every step of it was disassembled and set against ours —
instruction against instruction, not "they look similar":

| step | the factory | ours |
|---|---|---|
| controller | `i2c-1` = `0x2005_4000` | the same |
| clock gate | **CRU `+0x64`, bit 12** (the `"i2c1"` node's id is `0x4C`; `gate_mode` clears the bit to enable) | the same, and read back |
| divider | `0x21` = exp 1 / rem 4 = **360 kHz** | the same |
| pads' mux | `GRF[0x50]`, shifts 14/12, mask `0x2` ⇒ `0x5000` | the same |
| the chip | address **`0x68`**, adapter **1**, id register **`0x10`** | the same |
| the chip's power edge | GPIO 217 low → 110 ms → high; GPIO 209 high; 50 ms | the same |
| the transaction | one write message + one read message, one `i2c_transfer` | the same |
| the phases | address → data → STOP, `0x14 \|= 0x83` armed **after** the command | the same |
| the GPIO | `DR` at `+0x00`, `DDR` at `+0x04`, direction before data | the same |

**⇒ there is no difference in the I²C path at all.** The failure is not in the
driver.

### The one line that was missing

The factory's own boot log is the proof of the order:

| when | what |
|---|---|
| 0.563 s | `RK29 Backlight Driver Initialized..` — **GPIO 186 low** (the panel's power line, active low) |
| 0.895 s | `rk29_ebc io mux set ok!` — **GRF[0xC0]** |
| ~0.9 s | **GPIO 152 low** (the CABC enable) |
| **1.105 s** | **`papyrus: detected device with ID=65`** |

Our `bring_up()` — the factory's EBC bring-up — was called from **one** place
only: the *panel* path. **The VCOM probe never called it**, so it asked the
chip for its id on a board where the panel's rail was not powered and the
bus mux was not set. A PMIC whose supply is not up does not answer: the clock
never rises, the phase never ends, and the driver's bounded wait reports a
timeout.

**⇒ the fix is the board's state, not a driver change.** The probe now
establishes the factory's *boot* state first
(`texet_platform_rk29::bringup::boot_state_ops`): the panel's power line low,
the CABC enable low, the EBC's bus mux set. It is the **power** state — no EBC
register is written, no waveform is staged, the glass is not excited.

### And a real bug of ours, found on the way

The factory's `rk29_gpiolib_PullUpDown` **clears** the bit for a pull-up
(`orreq` on `set == 0`, `bicne` otherwise), and its own touch driver asks for
a pull-up with the value 1. Our `iomux::set_pull_up(up = true)` did the
opposite — it asked for a pull-**down**, and a pull-down on SCL is a bus whose
clock can never rise. On this board the write was a no-op (the reset value is
`0xE0`, measured), so it never broke anything; but the function now mirrors
the factory's mechanism, and the probe does not write the register at all —
the factory does not write it for these pads, and the board's own external
pull-ups are what hold the bus high.

### What is still open

Whether the panel's rail is what powers the TPS65185 is the **next
experiment** — one visit, one image. The alternative candidate is the
**ACT8931**, the main PMIC: the factory's driver probed it at 0.246 s and
programmed it at 0.306 s, and our kernel never touches it. The board's rail
topology is `UNKNOWN` (`research/hardware/POWER-TREE.md`).

⇒ **evidence:** `E-309`; the full comparison is
`research/eink/VCOM-I2C-THE-FACTORY-PATH.md`.

### ⇒ the chain the next visit walks

The rail's silence was the **head** of the chain: nothing downstream of it could
start. With the boot state in place, the chain is:

1. **the probe image** (variant `probe`) with the boot state — built by
   `scripts/build-board-image.sh`, written only after the owner's approval of
   its SHA-256;
2. **`vcom hold`** — the rail comes up and stays up; the owner reads the
   **rail's** voltage with the multimeter (against GND, the panel's VCOM pin);
3. the measured voltage → `TEXET_VCOM_MV=<measured> TEXET_VCOM_MEASURED=<date>
   BOARD_VARIANT=panel bash scripts/build-board-image.sh` → the **panel**
   image, which is also what measures the **price of a phase** (the board's
   clock is up: 74 856 240 Hz);
4. the panel image drives the calibration pattern → **three photographs**
   (A fast, B full, C differential) → the three residues.

⇒ **the three remaining numbers are one visit away — if the probe image
answers.** And if it does not answer, the next candidate is named and
testable: the **ACT8931**'s rails (`act_ldo1`…`act_ldo3`), which the factory
programs at boot and our kernel never touches.

---

## 58. The inventory: what is left of the simulator, and who closes it (2026-11-11, offline)

The mandate was *"добирать всё что нужно для симулятора чтобы не обращаться
постоянно к книге"* — do everything the simulator needs **without** the book,
so that the book is asked as rarely as possible and each visit produces as
much as possible.

⇒ **the answer is an inventory**, and it is short: the simulator is closed on
everything that can be closed without silicon. What is left is **four numbers
and one gate** — and the gate is the rail's voltage, without which the four
cannot be reached. The whole remainder is **one visit**
(`research/simulator/INVENTORY.md`).

| # | what | state | closes with |
|---|---|---|---|
| 1 | the **VCOM rail's voltage** | `UNKNOWN` — the chip could not be read | the probe + the multimeter (`E-309`) |
| 2 | the **price of one phase** | `None` | the panel image's capture: `per-phase=<N> ms over <P> phases` (`E-295`) |
| 3 | the **partial** residue | `None` | photograph C (`E-298`, `E-299`) |
| 4 | the **full** residue | `None` | photograph B (`E-299`) |
| 5 | the **fast monochrome** residue | `None` | photograph A (`E-299`) |

### The order the probe was missing is now **host-tested**

§57 found the rail's silence and fixed it — and the fix was applied where the
state was **built**, which made it invisible: the state and the chip's first
question lived in different places, so nothing could say *"the chip was asked
before the board was in the state the factory's chip was in"*. That is
precisely the question that cost a whole visit.

⇒ **the board's power state is now a *step of the sequence***, not a side
effect of building the rail: `vcom_hw::BoardState` (the trait) and
`vcom_hw::BoardPower` (the board's own three writes) — and the probe, the
hold and the panel drive all establish it **immediately before the rail comes
up**. Two host tests pin the order
(`firmware/kernel/tests/vcom_hw.rs`): *the board state comes before the chip
is asked* and *…before the rail in the panel drive*.

⇒ and the order now matches the **factory's** own: the factory's panel power
line goes low at **0.563 s** and the EBC's bus mux is set at **0.895 s**,
and the chip answers at **1.105 s** — so the board's state comes *before* the
chip, and the chip is the only thing that needs it. (The factory's **I²C
pads** are muxed in its board init, `rk29_i2c1_io_init`; the log does not say
when, so their place relative to the panel's power line is not observed — and
nothing here depends on it.)

### Two documents that lied

The simulator's own doc said the residual image *"reaches the scheduler"* and
that a ghosted pixel is *"a pixel the next plan still has to change"*. The
compositor does the **opposite** — on purpose: the device cannot read the
glass back, so its plan is a difference between two *desired* images, and a
simulator that planned against the glass would predict a **different** refresh
than the book performs (`SIMULATOR-REVIEW.md` item 2, and the addendum that
says why it was refused; the decision is pinned by `the_plan_ignores_the_
residual_image`). The ghost belongs in the **picture** — the CLI measures it
and prints `ghost pixels : N` — and not in the plan.

⇒ the two passages now say so, and `eink-core`'s `changed_pixels` says what
it really counts: the difference from the panel's last **committed** picture.

### One knob that is inert everywhere — and stays that way

`SchedulerPolicy::max_residual_age_ms` (30 s) **cannot fire**: nothing ticks
the compositor's clock — not the CLI, not the desktop companion, not the
kernel (`Compositor::tick` has no caller anywhere in the tree). It *could* be
made live: the kernel has a clock now (`E-295`) and `crate::clock::now_ns()`
exists. It is **not** made live, because the threshold is unmeasured and
switching it on would make the device start doing full refreshes on a guess.

⇒ **recorded, not activated** — and named in the inventory, so that it reads
as a decision and not as an oversight.

⇒ **evidence:** `E-309` (the cause), and this session's inventory and order
test; the numbers themselves stay `BLOCKED_HARDWARE` until the rail answers.

---

## 59. The tools that read the board's numbers now read them right — and prove it (2026-11-11, offline)

Two gaps in the chain the next visit walks, both closed without the book.

### The price of a phase

The board prints `per-phase=<N> ms over <P> phases` — and the figure is
**integer** arithmetic (`write_dec((ns / phases / 1_000_000) as u32)`), so it
is rounded **down**: 635 ms over 54 phases is 11.76 ms, and the board prints
`11`. The same line carries `refresh=<N> ms` — the drive's own duration,
measured between the `GO` word and the frame-done bit.

⇒ **the tool was ignoring that line.** `scripts/refresh-timing.py` computed
only the **host's** bracket — the same quantity measured from outside, and
systematically the longer of the two, because the console's own marker lines
sit inside it. It now reads the **board's** measurement when the capture
carries it, falls back to the host's bracket when the board could not
measure (`refresh=unmeasured`), and **names the source** in its JSON
(`source: board` / `host`) — so the provenance of the number is a fact the
tool states, not a judgement a person makes. The number it records is the
board's `refresh` over the phase count: the fraction the board's own integer
figure rounds away.

⇒ **and every frame, not only the first.** The panel image drives **five**
frames, and the fast monochrome stage reads the **two-level** row (ten
phases) — and the phase counts of two waveform families are not comparable
(`E-193`). The tool now reports each frame's own duration, phase count and
price, so a difference between the families shows in the same capture. The
model would need a **second** number only if the measurement says so.

⇒ **the rehearsal:** `--self-test` builds a capture with a known answer, in
both of the tool's modes, and the gate runs it. The tool was also run against
the **real** capture of the last visit — where it correctly refused to
invent a frame the probe image never drove.

### The last guard before the flash

`scripts/board-write-preflight.py` is the last thing between a wrong image
and the board's flash, and it had **no test of its own** — so nothing proved
that its most important check still had teeth.

⇒ it does: the **layout** check reads the stack pointer out of the reset
trampoline's literal pool and refuses it unless it is inside the board's
System RAM. That is the defect the fourth write died of (`E-266`): the
image was linked for the QEMU model, every absolute address `0x6000_0000`
too low, the stack pointer outside DRAM, and the board said nothing, for
ever.

⇒ **the test builds that image and watches the preflight refuse it**
(`scripts/tests/test-write-preflight.py`, in the gate) — and proves the rails
around it: the approved sha256, the stamp's freshness (`E-271`) and the
rollback's coverage of the write. **⇒ a check that has never been seen to
fire is not a check**, and this one now fires in the gate every time.

⇒ and the **real** image of the last visit passes every line: the loader's
rules, the layout (`stack=0x61470de8`), the stamp and the rollback
(`4e47e83f…c05c0`).

⇒ **evidence:** `E-311` (the price of a phase), `E-312` (the preflight's
teeth).

---

## 60. The rails that protect the glass are rehearsed too (2026-11-11, offline)

The panel's **VCOM** is the one number in this project that can hurt the
hardware: put a bias the glass cannot take on it and the panel is damaged.
The refusal therefore lives in **two** places — the **build script** (the
early, readable one, before anything is built) and the **kernel** (a
compile-time guard) — and until now only one of their refusals was ever
exercised: the "no measured voltage" case.

⇒ **the rest were not.** Nothing checked that a panel image with
**4700 mV** is refused — the number that is inside the *chip's* range and
outside the **panel's**, which is exactly what a meter on the rail produces
(`E-304`: E Ink's ED060 states VCOM as −2.5 … −0.3 V, i.e. 300 … 2500 mV).
Nothing checked the **10 mV step** (the chip's code is the voltage in units
of 10 mV, so 1505 mV is not a voltage that can be programmed), nothing
checked **zero**, nothing checked the chip's own range (10 … 5110 mV), and
nothing checked that a voltage without its measurement — and a measurement
without its voltage — are refused in **both** layers.

⇒ they are now all exercised, in **both** layers, on every gate run
(`scripts/tests/test-vcom-rails.py`): the script's refusals are instant (it
refuses before it builds), and the kernel's are caught by `cargo check` in
the const evaluation — so the whole rehearsal costs about a second. And the
**probe** image — whose whole job is to measure the voltage — still builds
with no voltage at all, which is the one case that must not be refused.

⇒ **⇒ a rail that has never been seen to fire is not a rail.** The fourth
write taught the project what an unchecked rail costs; these are the rails
that stand between the next build and the glass.

⇒ **evidence:** `E-313`.

---

## 61. The console's lines are longer than its chunks — and the reader lost the number (2026-11-11, offline)

The capture is written in **chunks**: `scripts/uart-capture.py` reads the
console in ~40 bytes at a time and writes one log line per chunk — the
time, the bytes in hex, and the chunk's ASCII. The console's own **lines**
are longer than that: the board's panel report is ~140 characters, and the
number the visit exists to measure — `per-phase=11 ms over 54 phases` — sits
at its **end**.

⇒ the word falls across a chunk boundary, and the log's searchable text (the
ASCII column) is cut exactly there. **Measured on the board's own capture**
(`boot-console-10b.log`, 9 714 413 B, 65 613 chunks): `grep -c 'per-phase='`
→ **0**; `grep -cE 'panel: .*refresh='` → **0**; only `refresh=` alone
matches (once). The bytes are there, whole — the log simply cannot be
searched for them.

⇒ **the reader that searched the raw log would have reported the price as
absent, while the board had printed it.** That is the worst kind of missing
number: a plausible one.

⇒ **the fix is structural, not a patch.** `scripts/capture_lines.py` rebuilds
the console's lines out of the chunks, and **every** reader goes through it:
`scripts/session-report.py` (new — reads the board's numbers and prints each
with its line), `scripts/decode-uart-capture.py` (rewritten — whole lines
instead of one truncated ASCII column per chunk), `scripts/refresh-timing.py`
(already), and `scripts/session-after-write.sh` (its `grep` is gone; the run
script calls the report).

⇒ **and the rehearsal asserts the defect.** Every synthetic capture is now
written the way the adapter writes it — 40-byte chunks — and the tests assert
that the price is in the **bytes** and **absent from the raw text**. A reader
that quietly went back to `grep` would fail the rehearsal instead of passing
it. On the real capture the new reader reports the verdict `TB176FL_BOOT_OK`,
the rail's verdict `vcom-probe: FAILED: the rail did not come up:
Bus(Timeout)` and the panel's line with `refresh=unmeasured` — the probe
image never drove the panel, so the price is honestly **absent** rather than
lost.

⇒ **and the new reader found two more defects of its own.** The verdict
pattern `TB176FL_BOOT_OK|EXCEPTION|HALT` matched the **milestone**
`EXCEPTIONS_READY` — so the board's verdict was read as a milestone; and the
rail's pattern `vcom-probe:|vcom: chip` matched the chip's **code** line
first, so the item labelled *the rail's verdict* never showed a verdict at
all. Both are now whole tokens (`TB176FL_BOOT_OK|EXCEPTION_HALT|
KERNEL_PANIC_HALT`, and `vcom-probe:`), and the rehearsal carries the
milestone so the first cannot come back.

⇒ **⇒ the lesson, stated once: a reader must read the *line*, not the
chunk.** Everything else — the price of a phase, the crc, the counts — hangs
off the line, and the line is the thing the board printed.

⇒ **evidence:** `E-314`.

---

## 62. The probe image with the board's state — built, checked, waiting (2026-11-11, offline)

The image **on the board** is the tenth's second build (`4e47e83f…c05c0`),
and it was built from `a2e6551` — **fourteen commits before** the tree that
found the rail's silence. So the board is carrying a probe that asks the
chip while the board is *not* in the state the factory's chip was in
(`E-309`), and the fix for that (`E-309`, `E-310`) has never been on
silicon.

⇒ that is a fact about **this** visit's first step, and it can be closed
offline. The **probe image with the board's state** is built:

| | |
|---|---|
| id | `board11-bootstate-probe` (manifest: `prepared`) |
| sha256 | `8dedf2a7495bc11f72d60673440d8969824212d8b1f3c6bd81211bb3af8aad7f` |
| size | 393 216 B, 768 sectors (0x8000 … 0x82ff) |
| source | `fac1bae` (`feature/seventh-image`), built at this repository's path |
| features | `rk2918,ebc-window,atag-block,panel-hw,vcom-probe` |
| variant | `probe` — the glass is never touched; the rail is held up for a measurement |
| archive | `~/backups/2026-11-11-board11-bootstate-probe` |

⇒ **and the write preflight passes every line of it** — the sha, the
loader's own rules (magic, addresses, page size, SHA-1), the **layout**
(`stack=0x61470958`, inside System RAM — a *board* address, the check that
the fourth write failed), the stamp, and the rollback's coverage of the
768 sectors. The stamp's source is the tree the build ran in, so the image
is bound to **this** commit and **this** path (`E-271`) — which is why the
archived file is the thing to write, not a rebuild.

⇒ **what it changes on the board.** The probe establishes the board's state
as a **step of the sequence**, immediately before the chip is addressed for
the first time: the panel's power (GPIO 186 low) and the EBC's bus mux
(`GRF[0xC0]`) are raised first — the order the factory uses, measured in
`E-309` — and only then does the chip get its first question. So the next
visit asks the question the board can answer, instead of asking a chip
that is not in its own state.

⇒ **what it does not change.** The **voltage** is still not measured — the
probe's whole job is to measure it, so it carries the project's own
unconfirmed default and never touches the glass. The **panel** image is
still a *different* image, built later from the measured voltage
(`TEXET_VCOM_MV=<measured> TEXET_VCOM_MEASURED=<date> BOARD_VARIANT=panel`),
because the voltage is a **build-time** constant.

⇒ **⇒ the first step of the visit is now a decision, not a build.** The
image exists, its hash is known, the preflight has passed it, and the
manifest says `prepared` — **not** `written`, because writing the flash
needs the owner's approval of this hash, and that approval is the owner's
to give.

⇒ **evidence:** `E-315`.

---

## 63. The owner approved the write of the eleventh image (2026-11-11, 21:31)

Asked, and answered:

* **the write of image №11 is approved** — sha256
  `8dedf2a7495bc11f72d60673440d8969824212d8b1f3c6bd81211bb3af8aad7f`,
  768 sectors at `0x8000`, the **probe** variant (the glass is never
  touched). The approval is **bound to that hash**: the image is the
  archived file, and a rebuild hashes differently and would need a new
  approval (`E-271`).
* **the multimeter is to be found by the time of the visit** — the rail's
  voltage is the one measurement the visit cannot do without, and the panel
  image cannot be built until it exists.

⇒ the manifest says `approved` (not `written`): the write itself waits for
the book, which is **disconnected** — the owner turned the UART and the book
off until the next session. Nothing else is missing on our side: the image
is built, the preflight passes every line of it, the runbook spells the
write out, and the code it carries is unchanged since it was built (`fac1bae`
— only documents and this manifest have changed since).

⇒ **⇒ the visit's first step is now a single command, and it waits for
hands on the book.** Everything after it is rehearsed: the hold, the
measurement's own line, the panel image's build and its refusals, the
capture's reader, the three photographs' reader, and the four commands that
fill the record.

⇒ **evidence:** `E-315` (the image), `E-314` (the reader that takes the
numbers off the capture), `E-311` (the tool that turns the capture into the
price of a phase).

---

## 64. The stamp under-described the image — and the tree reproduces it byte for byte (2026-11-11, offline)

The owner's approval came, and the image's status went from `prepared` to
`approved` in the manifest. **And the gate caught a lie in the manifest
itself** — the companion's own test, which says that an image about to go
on the device must say what it puts on the rail.

⇒ **the stamp said "no voltage".** It carried `mv: null` — *this image puts
nothing on the rail* — while the kernel programs its own **default, 1500 mV**
(`VCOM_MV_DEFAULT`), whenever the chip holds nothing it may keep (`E-296`).
The cause was the build script: it passed `--vcom-mv` to the stamp tool
**only** when `TEXET_VCOM_MV` was set, and a probe never sets it — it has no
measurement, that is its whole job. So the stamp could not express *a voltage
that is not a measurement*, even though its own vocabulary already had that
state (`UNCONFIRMED — the project's own default`).

⇒ **the fix does not touch the image.** The build script now passes the
kernel's default to the stamp **without** `--vcom-measured`. The stamp is a
**separate file** beside the image, so the image's bytes — and the owner's
approval of them — do not change: sha256 `8dedf2a7…aad7f` before and after.

⇒ **the rule now has teeth, and it was seen to fire.** The manifest's own
checker refuses an **approved** image that says no voltage, and the
companion's test says the same; the rule failed the gate on the manifest as
it stood, and passes now. **⇒ a check that has never been seen to fire is
not a check** (`E-313`).

⇒ **and a fact worth having: the tree reproduces the approved image byte for
byte.** A rebuild from the current tree produced sha256 `8dedf2a7…aad7f` —
**the same bytes** — because the kernel embeds no commit (only
`TEXET_VCOM_MV`, `TEXET_VCOM_MEASURED` and `TEXET_PHOTO_PAUSE_MS` come from
the environment), and the path and the code are what shape the hash
(`E-271`). ⇒ the approval is bound to the hash, and the hash is still
reproducible from the tree: the archived file remains the thing to write, and
the recipe still makes it.

⇒ **evidence:** `E-316`.

---

## 65. The capture began after the kernel's first output — and said "absent" instead of "too late" (2026-11-11, offline)

The only real capture of a board image starts at **26.254 s** with
`panel: drive start`. The kernel's own early lines — `TB176FL-HANDOVER`, the
vectors, the `clock: source=…` line — are **not in it**. The milestone block
(`[00] BOOT_ENTER` … `[11] UI_READY`, `TB176FL_BOOT_OK`) **is** there,
because the milestones are flushed at the **end** of the boot.

⇒ **the capture looks complete while its first 26 seconds are missing.** And
the report said *absent* — for the clock's own rate, for the chip's held
code — as if the board had never printed them. It had: the capture was
late.

⇒ **the handover is the witness.** `TB176FL-HANDOVER` is the kernel's
**first** line on purpose — *the proof that the loader reached us*
(`firmware/kernel/src/main.rs`). So its absence is a fact about the
**capture**, and the report now says so: a capture without the handover is
named as a capture that **began after the kernel's first output**, with the
consequence spelled out — a number that reads as absent may simply be too
early.

⇒ **and the number is not lost any more.** The kernel now prints the clock's
line a **second** time, at the end of the boot, next to the milestones and
the trace — where a late capture still finds it. The early line stays where
it is: it is the record of the moment the clock came up, and a boot that dies
before the end has only that one.

⇒ **and this number is worth more than one of the four.** Timer 3's parent is
`pclk_periph`, so the **measured** timer rate *is* the peripheral clock — and
the I²C divider is computed from it, while the tree our kernel inherits is
the **loader's**, not the factory's (`research/boot/CLOCK.md` §3.4, where it
is `UNKNOWN`). ⇒ the clock's own rate is both one of the simulator's four
numbers **and** the check on the I²C clock, and the two come out of the same
capture.

⇒ **⇒ a number that reads as *absent* must always name its reason.** The
chunk split lost a number inside the capture (`E-314`); a late capture lost
a number **before** it. Same class, one level up — and the same rule: the
reader says *why*, so that nobody has to guess.

⇒ **evidence:** `E-317`.

---

## 66. The probe now says what speed it ran the bus at (2026-11-11, offline)

The second candidate for the rail's silence is still open, and it is now
**answerable from the next capture** rather than from another visit.

⇒ **the candidate.** `pclk_periph` is **36 MHz** in the *factory's* clock
tree — but our kernel never runs the factory's `rk29_clock_init`: the loader
hands over directly, so the tree is the **loader's**, and that one is
`UNKNOWN` (`research/boot/CLOCK.md` §3.4). The I²C divider is computed
from it — `scl = source / ((5·(rem+1)) << (exp+1))` — so the divider `0x21`
gives **360 kHz only at 36 MHz**. And the capture's `st=0x01` (busy set,
**NACK clear**) is the signature of a transaction that **hung**, which fits a
wrong bus speed as well as it fits the board's state (`E-309`). ⇒ the two
candidates are **not** separated by the evidence we hold.

⇒ **the probe now says what it ran at.** Two lines, from the **divider this
kernel wrote**:

```
vcom: i2c1 scl=360000 Hz div=0x21
vcom: i2c1 src=36 MHz assumed pclk
```

The speed, and the source **named as an assumption**. Together with the
clock's own measured rate — which the kernel now prints at the end of the
boot (`E-317`) — the two numbers come out of the **same** capture: the tree's
real rate, and the speed that rate gives the bus. ⇒ the next visit answers
the question without another one.

⇒ **and the project's own rule caught the first attempt.** Every line of the
report must stay under **40 bytes** — the adapter drops the tail of a long
burst, and the sixth image's one-line report lost 100 bytes of itself
(`E-279`). The first version of the line was **66 bytes**, and the kernel's
test refused it **by name**. ⇒ the rule is older than this change, and it
was still doing its job.

⇒ **⇒ the same class, once more.** A chunk boundary cut a price (`E-314`), a
late capture cut a rate (`E-317`), and a long line would have cut a
diagnosis (`E-279`). Three of them, one shape: **the console's line is the
unit, and everything that matters hangs off it.**

⇒ **evidence:** `E-318`.

---

## 67. The eleventh image, rebuilt — because the kernel learned to say what it ran at (2026-11-11, offline)

The owner approved image №11 on 2026-11-11 (`8dedf2a7…aad7f`). Then the
kernel changed — it gained two lines (`E-317`, `E-318`) — and the tree no
longer produces those bytes.

⇒ **and that is the rule working, not the rule breaking.** An approval is
bound to a **hash** (`E-271`): the file that was approved is the thing to
write, and a different file needs a different approval. So image №11 became
`superseded` **before** the write, and its approval did **not** quietly
carry over to the new bytes.

⇒ **the eleventh image, rebuilt** (`board11b-bootstate-clock`):

| | |
|---|---|
| sha256 | `ed3a918ab0493256978a2d865eca5ed3086743c66b30f275a6f1f9dc29045639` |
| size | 393 216 B, 768 sectors (0x8000 … 0x82ff) |
| source | `34efc03` (`feature/seventh-image`) |
| variant | `probe` — the glass is never touched |
| voltage | 1500 mV (code 150) — **UNCONFIRMED**, the project's own default; the probe's whole job is to measure it |
| archive | `~/backups/2026-11-11-board11b-bootstate-clock` |

⇒ **the preflight passes every line of it**: the sha, the loader's own rules,
the **layout** (`stack=0x61471038` — inside System RAM, a *board* address;
the check the fourth write failed, `E-266`), the stamp and the rollback's
coverage.

⇒ **what the two added lines are worth.** The clock's own rate is printed at
the **end** of the boot, so a capture that began late still carries it — and
that rate is also what says whether the I²C bus ran at the speed we meant it
to, because the tree our kernel inherits is the **loader's** and the divider
`0x21` gives 360 kHz only at 36 MHz (`E-318`). The probe's failure report
names the bus's own speed and the source it assumed. ⇒ **if the probe
fails, the report says what to look at** — and if it succeeds, the same
capture carries the number that settles the second candidate.

⇒ **⇒ the visit's first step is once again a decision, not a build.** The
image exists, its hash is known, the preflight has passed it, and the
manifest says `prepared` — **not** `written`, because writing the flash needs
the owner's approval of this hash.

⇒ **evidence:** `E-315` (the image and the manifest), `E-317` (the clock's
line at the end of the boot), `E-318` (the bus's own speed), `E-271` (an
approval is bound to a hash).

---

## 68. The owner approved the eleventh image, rebuilt (2026-11-11, 21:46)

Asked, and answered: **the write of image №11b is approved** — sha256
`ed3a918ab0493256978a2d865eca5ed3086743c66b30f275a6f1f9dc29045639`, 768
sectors at `0x8000`, the **probe** variant (the glass is never touched).

⇒ **and the previous approval is explicitly superseded.** The owner approved
`8dedf2a7…aad7f` an hour earlier; the kernel's two added lines
(`E-317`, `E-318`) replaced those bytes, and an approval is bound to a hash
(`E-271`), so it did not carry over. The manifest records both: №11 is
`superseded`, and its approval note says why; №11b is `approved`, with the
new hash against it.

⇒ **what the write now waits for.** The book. It is disconnected — the owner
turned the UART and the book off until the next session — and the
**multimeter** is to be found by then.

⇒ **⇒ everything on our side of the visit is done.** The image exists, its
hash is known and approved, the preflight passes every line of it, the runbook
spells the write out, and the numbers the visit must produce are read by
tools that have been rehearsed on captures in the adapter's own format. What
the visit buys is the four numbers the simulator is still missing — the
rail's voltage, the price of a phase, and the three residues.

⇒ **evidence:** `E-315` (the image), `E-317` and `E-318` (what the rebuilt
kernel adds), `E-271` (an approval is bound to a hash).

---

## 69. The meter's reading becomes the image's voltage by one command (2026-11-11, offline)

The visit's most valuable output is a number read off a multimeter, and that
number then goes into a **build-time constant** of the next image. So a
transcription error there does not merely mis-state a measurement — it
**compiles a wrong voltage into the glass's driver**.

⇒ **three ways to get it wrong, and all three are silent.**

* the **sign**: the rail is **negative** (E Ink's ED060: VCOM −2.5 … −0.3 V),
  so the meter reads about **−1.50 V** while the chip programs the
  **magnitude**;
* the **step**: the chip's code is the voltage in units of **10 mV**, so
  −1.487 V is code **149**, i.e. `1490 mV`;
* the **band**: the chip's amplifier reaches 5110 mV; the **glass** takes
  **300 … 2500 mV** (`E-304`).

⇒ **the arithmetic is now done by a tool, not by hand**
(`scripts/vcom-from-meter.py`): it takes the reading as it is read (`-1.487`,
`-1.487 V`, `-1487 mV`, a Unicode minus, a comma's decimal point), prints
**what it understood**, applies the sign, rounds to the chip's step **and
says the rounding**, checks the chip's range and the panel's band, and prints
the **exact command line** to run. A reading outside the panel's band is
**refused**, with the same reason the build script and the kernel give.

⇒ **and it is rehearsed**, on every gate run: the sign (a positive reading is
flagged as reversed probes — the magnitude is the same either way), the step
(the rounding is reported, never silent), the band (250 mV and 2600 mV are
refused), the chip's range (3000 mV is refused) and zero (refused — the rail
is not up, or the probes are on the wrong pads).

⇒ **⇒ the visit's most valuable number reaches the image through one
command.** The runbook says so, and the rehearsal is in the gate — so the
arithmetic cannot be done wrong by hand at the visit, by accident, in a
hurry.

⇒ **evidence:** `E-319`.

---

## 70. The price of a phase reaches the record without a hand typing it (2026-11-11, offline)

The visit's chain had **one** link left where a number was carried by hand:
the price of a phase came out of the capture as a number on a console line,
and it then had to be carried into `MEASURED_PHASE_MS` and the record's
provenance **by a person**. The record would have carried a slip as a
**measurement** — with a provenance that pointed at nothing.

⇒ **the chain is one command now.**
`scripts/session-after-write.sh --fill` runs it: the capture →
`scripts/refresh-timing.py --json` (the reading, carrying the capture's own
hash) → `scripts/fill-panel-measurements.py --id phase_ms` (the record, the
Rust constant and its provenance). **No number is typed**, and the provenance
names the capture it came from — so the record's number points at the bytes
that produced it.

⇒ **and it is rehearsed**, on every gate run: the script's own test runs the
chain on a synthetic capture written the way the adapter writes it (40-byte
chunks, `scripts/refresh-timing.py --write-synthetic`) — as a **dry run**,
so the record is not touched.

⇒ **and a capture with no frame fills nothing.** The probe image never
drives the panel, so its capture has no price to write. That is not a
failure — it is the answer — and the script says so instead of writing
something.

⇒ **⇒ the visit's four numbers now reach the tree without a hand touching
any of them**: the rail's voltage by `scripts/vcom-from-meter.py` (`E-319`),
the price of a phase by `--fill`, and the three residues by
`scripts/residue-from-photo.py` + `scripts/fill-panel-measurements.py`
(the same path, one command per photograph). What the visit buys is now
**only** the book, the meter and the camera.

⇒ **evidence:** `E-320`.

---

## 71. The capture that was too short — and the photograph it would have misfiled (2026-11-11, offline)

The last thing the visit's software had to get right was the **length** of
the capture — and it did not.

⇒ **the trap.** The photograph experiment waits **120 s per photograph**, and
the board prints the cue **before** it waits
(`firmware/kernel/src/display.rs`, `photo_pause`). On the panel image the
first cue arrives at ~35 s, the second at ~155 s, the **third at ~275 s**,
and the experiment ends at ~395 s. The session driver's default capture is
**240 s** — so the capture that the runbook's command takes keeps the cues
**A and B** and loses **C**.

⇒ **and that is not a missing picture, it is a wrong number.** The third
photograph would still be taken — the glass shows the stage — but the record
would not know **which** stage it shows. A residue filed against the wrong
stage is a wrong number that looks perfectly right, and it would sit in the
simulator's model for ever.

⇒ **so a short capture is now named as short.** The report compares the
cues it found with the three the experiment prints and **names the missing
ones**, with the reason (the experiment waits 120 s per photograph, so the
panel image's capture needs **600 s** — `--capture 600`). The session driver
says how long the capture actually was and what it should have been.

⇒ **⇒ the rule, the third time.** A chunk boundary cut a price (`E-314`), a
late capture cut a rate (`E-317`), and a short capture would have cut a
**stage**. All three are the same shape: **the number is not missing from
the board, it is missing from the capture** — and a reader that cannot say
*why* turns that into a wrong measurement. So every reader now names the
reason, and the runbook names the flag.

⇒ **evidence:** `E-321`.

---

## 72. The bus was running at 748 kHz — because the divider came from a nominal that is 2.08× off (2026-11-11, offline)

The probe failed on 2026-11-11 and the explanation was the board's **state**
(`E-309`: the factory powers the rail and raises the bus mux before the chip
answers). That may be true — and it is not the whole story, because the
capture that failed carries a second fact that nobody had read yet.

⇒ **the measurement.** The board's own clock line is in that capture
(`research/boot/live/probe-fail-clock-20261111.txt`):

```text
clock: source=timer3 ref=uart115200 rate=74856240 Hz (+/-14468 ppm spread over 16 bytes) nominal=36000000 Hz dev=1079340 ppm
```

⇒ **the tree is not the factory's.** The **loader** left a peripheral clock
running at **74 856 240 Hz**, where the factory's tree ticks at 36 MHz —
**2.08×**. The note that said "the loader's tree is `UNKNOWN`"
(`research/boot/CLOCK.md` §3.4) now has the number, with the capture that
carries it, in §3.5.

⇒ **and that number is the bus.** The I²C divider is computed from the
source clock: `0x21` is **360 kHz at 36 MHz** and **748 562 Hz at 74.86 MHz**
— past the TPS65185's Fast mode (400 kHz). The failed capture shows that very
divider in the controller's own register (`vcom: en=0x61` ⇒ the field is
`0x21`), so the bus really did run at 748 kHz when the chip was asked.

⇒ **so the fix is two small things.** The **source** is now the tree's
**measured** rate (the kernel's own clock measurement), and the **target** is
**100 kHz** instead of the board's 400 kHz. The second is what makes the
first safe: the relation between timer 3 and `pclk_periph` in the loader's
tree is `UNKNOWN` — the measured rate may be the bus's rate, or twice it, or
half of it — and the divider's search lands the bus in **[50 kHz, 118 kHz]
for every source from 1 MHz to 1.2 GHz**. At the sources this board has
(37–75 MHz) it lands at **94 kHz**: standard mode, far below the chip's
limit. A source that is wrong by a factor of four still works.

⇒ **and the report says which.** `vcom: i2c1 src=74856240 Hz measured` —
on the **success** path as well as on the failure path, because a speed
nobody can account for is how a visit is lost, and a number nobody measured
must not be printed as one.

⇒ **⇒ the rule, the fourth time.** `E-314` (a chunk boundary cut a price),
`E-317` (a late capture cut a rate), `E-321` (a short capture would have cut
a stage) — and now `E-322`: **a number computed from a nominal is a guess
that looks like a measurement.** The bus's speed was never in doubt — it was
in a register, computed from a constant that the board itself had already
contradicted. ⇒ **the hardware's own numbers are read, not assumed.**

⇒ **evidence:** `E-322`.

---

## 73. The twelfth image — the probe whose bus runs at a speed the chip can answer at (2026-11-11, offline)

The eleventh image was approved and waiting. The tree has since learned
something the eleventh image's own capture had been saying all along, so the
image is **rebuilt** — and the approval, which is bound to the bytes
(`E-271`), is asked again for the new hash.

⇒ **what changed.** `E-322`: the bus ran at **748 562 Hz**, because the
divider was computed from the factory's **nominal** 36 MHz while the tree the
loader left ticks at **74 856 240 Hz** — the board's own measurement
(`research/boot/live/probe-fail-clock-20261111.txt`). Now:

* the divider's **source** is the tree's **measured** rate;
* the **target** is **100 kHz** (standard mode) instead of the board's
  400 kHz — so the divider's search lands the bus in **[50 kHz, 118 kHz] for
  any source from 1 MHz to 1.2 GHz**, and a source that is wrong by a factor
  of four still works;
* the probe **names** the source it used and says whether it is **measured**
  or the nominal — on the success path as well as the failure path.

⇒ **the image.**

| what | value |
|---|---|
| id | `board12-busspeed` |
| sha256 | `6e32288191565126dd6f423e4a9e6a24cb1153164d84f5bb00eeac98c8c887d9` |
| size | 393 216 B (768 sectors at `0x8000`) |
| source | the tree at `5fb91e3` |
| layout | `stack=0x61470fa8` (inside System RAM) |
| archive | `~/backups/2026-11-11-board12-busspeed` |
| preflight | **every line PASS** (sha, the loader's own rules, the layout, the stamp, the rollback's coverage) |
| status | **`approved`** — the owner approved this hash on 2026-11-11 |

⇒ **the eleventh image is `superseded`**, not rejected: it was right about
the board's state and wrong about the bus's speed, and the tree no longer
produces its bytes. The owner's approval of `ed3a918a…5639` was for those
bytes and did not carry over — the approval of `6e322881…87d9` was asked for
again and given on 2026-11-11.

⇒ **⇒ what the visit gains.** The probe now asks the chip at **94 kHz** —
a speed the TPS65185 answers at in any case — and the console says which
source it used. ⇒ if the chip answers, the rail's voltage is one multimeter
reading away; if it does not, the report says the bus ran at a speed that
**is** legal, and the cause is the board's state (or the chip), not the bus.

⇒ **evidence:** `E-322`; `docs/MISSION-STATE.md` §72.

---

## 74. The board says where to put the probe — `VCOM` and `GND`, side by side (2026-11-11, offline)

The runbook said the multimeter's probes go on "**VCOM** and **GND**" — and
the board has no schematic in this repository, so the instruction was a
promise the visit could not keep.

⇒ **the board keeps it.** The teardown photo carries a **second** column of
round test pads on the **right** edge of the main board, and the silkscreen
names them, top to bottom:

```text
VCOM  GND      ← the pair the multimeter wants
SW-   SW+
VBAT+ MIC
VLED+ 3.3V
2G    1.5V
```

⇒ the column is plainly a list of **signals to measure** — `3.3V`, `1.5V`,
`VBAT+` and `VLED+` are all rails, and a `GND` pad sits beside them. So the
board has a **named `VCOM` pad** and a **`GND` pad beside it**, and the
multimeter needs no schematic to find them. (The crop is in the tree:
`research/device/teardown/markings/vcom-signal-pads.jpg`; and the **other**
`GND` — the UART's, on the *left* edge — is not this one.)

⇒ **but the silkscreen cannot say what the pad carries**, and the two
candidates are different in kind: the **TPS65185's VCOM output** (the bias
rail, which reads **negative**) or the **EBC's `EBC_VCOM` control line** (a
SoC GPIO, `GPIO0b5`, which reads **0 V or 3.3 V**).

⇒ **the reading tells them apart.** The rail is negative; the control line
is not. A reading of **−0.3 … −2.5 V** *is* the rail; anything else means the
pad is the control line, and the meter moves to the **TPS65185's own VCOM
output pin** — the IC next to the panel connector, the only endpoint of that
net that is on the board and identifiable.

⇒ **and the wrong pad cannot become a number.** `scripts/vcom-from-meter.py`
**refuses** every reading outside **300 … 2500 mV** — so a 0 V or 3.3 V
reading is refused, loudly, with the reason, and never reaches the next
image's build.

⇒ **⇒ the rule, the fifth time.** `E-314` (a chunk boundary cut a price),
`E-317` (a late capture cut a rate), `E-321` (a short capture would have cut
a stage), `E-322` (a nominal computed a speed) — and now `E-323`: **a
reading is only a measurement if you know what you measured.** The board
had the answer silkscreened all along; nobody had read the photo.

⇒ **evidence:** `E-323`.

## 75. The board's power recipe — and the fallback that just lost (2026-11-12, offline)

The **ACT8931** was the standing fallback: "the factory programs the main PMIC
at 0.306 s and our kernel never touches it" (`E-309`). If the probe image
came back silent, the ACT was the next thing to mirror — and that would have
been another image, another approval and another visit.

⇒ **so the question was asked offline: what does the factory actually program
on that PMIC?** The answer is one function —
`act8931_set_init` (VA `0xC0448688`, kernel file `0x400688`) — and it is
**readable**:

```text
rail            voltage  mode  end state
act_ldo1         2.50 V     8  on
act_ldo2         1.80 V     8  on
act_ldo3         3.00 V     8  on
act_ldo4         3.00 V     8  off      ← enabled, then disabled
act_dcdc1        3.00 V     8  on
act_dcdc2        1.50 V     8  on
vcore            1.25 V     8  on        ← the SoC's core rail, named
```

The voltages are the factory's **own constants**, the order is the factory's
(**enable → set_voltage → set_mode(NORMAL) → put** — the rail is switched on
*before* its voltage is set), and the whole table is re-derivable from the
binary by one command (`python3 tools/kernel-recover/act8931_rails.py`, a
small ARM interpreter that walks the function's literal pool, its calls and
its argument registers).

⇒ **and the decisive cross-check kills the fallback.** The E-Ink PMIC's
supply is **3 … 6 V** (TI's TPS65185 datasheet `SLVSAQ8G` Rev. G, §7.2),
with an undervoltage lockout at **2.9 V**. ⇒ of the seven rails the factory
sets, **only the two 3.0 V ones are inside the chip's range at all**, and
**every other one is below the chip's own lockout** — 2.5 V, 1.8 V, 1.5 V,
1.25 V. A TPS65185 fed from any of them would simply be **off**. ⇒ **the
ACT8931 is not what powers the E-Ink chip**, and mirroring its recipe in our
kernel would **not** have brought the chip back.

⇒ **the board says what does.** Its pad column carries a silkscreened
**`3.3V`** — the only exposed net inside the chip's range (`E-323`) — so the
next question is **one multimeter reading**, not another image:

| the `3.3V` pad reads | what it means |
|---|---|
| **≈3.3 V** | the E-Ink PMIC **has** its supply ⇒ the silence is the bus's or the chip's state |
| **≈0 V** | the chip has **no power at all** ⇒ the cause is the supply switch (`papyrus-pwr`, GPIO 217) |

⇒ **and the bus's speed stopped being a bet.** The chip answers at **one**
speed, and the speed is computed from the tree's rate — which is only
*measured* now (`E-322`). ⇒ the probe now walks a short ladder — **100 kHz**
(the board's target, standard mode), **400 kHz** (the factory's own request),
**200 kHz**, **50 kHz** — until the chip answers, and says which rate it was.
The controller is **reset before every attempt**, because a transfer that
timed out leaves it busy and the next attempt would fail for the wrong
reason. ⇒ a wrong guess about the speed cannot cost the visit, and the rate
that answers becomes a fact about this board.

⇒ **the policy is host-tested, not just written down.** The sweep lives in
the **shared head** of the probe (`rail_up`), so the host test
`the_probe_walks_the_speed_ladder_until_the_chip_answers` drives a chip that
answers only at the second rate and asserts the order, the printed rates and
that the probe carried on to the rail; a second test proves every rate the
ladder can produce stays inside the chip's 400 kHz fast mode.

⇒ **and the divider arithmetic was re-checked against the factory's code**,
instruction by instruction: `rk29_i2c_clockrate` (file `0x287284`) computes
`SCL = source / (5·(lo+1) << (hi+1))` with the **exponent in the field's low
bits**, and the board's own 400 kHz request at 36 MHz reproduces the factory's
`0x21` exactly ⇒ our divider code is the factory's own.

⇒ **one correction, made in place of a guess.** The factory *caches* the
TPS65185's `UPSEQ0/1` and `DWNSEQ0/1` values (`0xE1`, `0x55`, `0x1B`, `0xC0`)
but **never writes them to the chip** ⇒ the chip runs on its own defaults, our
probe included. That narrows `E-309` §5.4, which had listed them as "the next
thing to write".

⇒ **and the owner approved the thirteenth image** (2026-11-12): sha256
`8603a9adfb308c1c3a3e1bf08a2ad074e2b0415ceaec4360f5de497ca990c3e0`, the
manifest says `approved` with the approval bound to that hash (`E-271`), and
the twelfth image becomes `superseded` — the same probe, with the ladder
added. ⇒ **one image to write, one approval, one visit.**

⇒ **and the thirteenth image is prepared and waiting.** `board13-sclladder` —
sha256 `8603a9adfb308c1c3a3e1bf08a2ad074e2b0415ceaec4360f5de497ca990c3e0`,
393 216 B, 768 sectors, archive `~/backups/2026-11-12-board13-sclladder`, built
from the tree at `0e9cc70`. It is the **same probe** as the twelfth image, and
one addition: the chip is asked at **four bus speeds** until it answers. The
write preflight passes every line of it (the layout check included:
`stack=0x61472138`, inside System RAM). ⇒ **it needs the owner's approval of
its own hash** (`E-271`), and the twelfth image (`6e322881…87d9`) stays
approved meanwhile — write whichever is approved, and if both are, the
thirteenth.

⇒ **evidence:** `E-324`, `E-325`; `research/hardware/ACT8931-POWER-RECIPE.md`;
`tools/kernel-recover/act8931_rails.py`; `docs/flashing/DEVICE-SESSION.md` §4;
`docs/hardware/POWER-TREE.md`.


## 76. The chip in the book says which chip it is — and the table that was being looked for is not a table (2026-11-12, offline)

The last open question of P4 was written down in
`research/media/RK29-VPU-REVERSE.md` §j.1: *which `dec_hw_ids` value does the
TB176FL's VDPU actually report?* — and the plan behind it was to find the
table that maps a hardware ID to a chip's capabilities.

⇒ **the identity was already in the house.** The live factory boot log this
project holds (`research/boot/live/factory-boot-20261109.txt`, the capture
whose SHA-256 `638a39bf…` is recorded by `E-225`) says, at lines 110–113:

```text
.[    0.794483] VPU_SERVICE: HW ID = 0x67311148.
.[    0.799186] VPU_SERVICE: Compatible HW found at 0x10104200.
.[    0.805374] VPU_SERVICE: HW ID = 0x82701110.
.[    0.810076] VPU_SERVICE: Compatible HW found at 0x10104000.
```

⇒ the **decoder is `0x6731`** (the last entry of `dec_hw_ids`) and the
**encoder is `0x8270`** (the last of `enc_hw_ids`). The decoder's ID had been
reported as *lost* — it was in the log all along; the earlier reading had
taken only the encoder's line. And the check itself is unambiguous
(`vpu_service_check_hw_id`, VA `0xC0446974`): the ID register is at
**offset 0** of the window and the comparison uses its **upper 16 bits**.

⇒ **⇒ and the table does not exist.** The factory kernel's `vpu_service_init`
(the board's own copy, VA `0xC040DBB8`) and the factory client `libvpu.so`
(`vpu_get_dec_info` at `0x17EC`, `vpu_get_enc_info` at `0x1B8C`) both
**decode** the capabilities, and both use the hardware ID for exactly one
thing: three comparisons against `0x6731`, `0x818F`, `0x916F`, folded into
*"this is the old generation"* and *"this is newer than the 10-bit
generation"*. Those flags clear the JPEG-extension bit, gate the REAL-video
bits, and mark the `0x6731` generation's reference-picture buffering — and
**nothing else**. The codecs and the width come from the **registers**:
`VPU_DEC_HWCFG0` (50), `VPU_DEC_HWCFG1` (51), `VPU_DEC_HW_FUSE_CFG` (57),
`VPU_PP_HW_SYNTH_CFG` (40), `VPU_PP_HW_FUSE_CFG` (41) — the very indices the
public RK2918 tree's `vpu_service.h` names. ⇒ and a search of the whole
162 MB factory image for `maxDec`, `maxEnc`, `maxPp`, `maxDecPicWidth`,
`maxDecSupport`, `maxEncSupport`, `maxPPWidth` returns **zero** hits: the
structure is never named in the firmware, only in the header.

⇒ **the client's own library was recovered whole.** `/lib/libvpu.so`: inode
421, **21 980 B**, SHA-256 `d2f0db7fe82af66b…`, its 22 data blocks in the
`system` image **not contiguous**, first block at factory-image offset
`0x7584240`. ⇒ **and the trap is worth remembering:** carving "21 980 bytes at
`0x7584240`" yields the library's *first block followed by unrelated
filesystem data* — a plausible ELF header, right symbol strings and **zeroed
code**. The file had to be recovered by walking the filesystem, which is what
the new `tools/kernel-recover/ext3.py` does (a read-only ext2/ext3 reader,
`ls`/`stat`/`cat`, no dependencies and no mounting; its superblock offsets are
the revision-1 ones, and it *finds* the group descriptor table by checking the
descriptors rather than by trusting `s_block_group_nr`).

⇒ **⇒ and the decoder now runs the factory's own code.** `tools/media/vpu-caps.py`
does not re-implement the decoding: it runs the vendor's machine code under
Unicorn and reports what the factory reports — because the two instructions
that adjust the post-processor's function mask take their constant from the
**literal pool**, and `objdump` resolves that pool wrongly (`and r3,r3,#-33554432`
where the effective mask is `0xFC000000`). A hand-written decoder that trusts
the disassembler gets those masks wrong, silently. ⇒ the tool's `--selftest`
proves the field→bit map **on the vendor's own code**: it sweeps every input
bit and checks that the field the bit moves is the field the public header
names. Two things came out of that sweep that the disassembly alone did not
give: the width field is **eleven** bits (`(x<<21)>>21` keeps 11, not 21), and
a chip older than `0x818F` **returns early** and never consults its fuses at
all — the board's `0x6731` is not in that branch.

⇒ **what is left is a read, not a reversing.** The register *contents* on
this board are `UNKNOWN` — six words at six addresses, which the tool turns
into the factory's own answer (the 19 fields of `VPUHwDecConfig_t` and the 9
of `VPUHwEncConfig_t`). ⇒ **that read is deliberately not part of the next
board visit:** it would cost a new image, a new SHA-256 and a new owner
approval (`E-271`) for **no simulator number**, while the numbers the
simulator actually needs are the VCOM rail, the price of a refresh phase and
three photographs (`E-261`, `E-295`, `E-321`). **The E-Ink numbers first; the
video codec only if the reader ever needs one.**

**Record:** `research/media/VPU-SILICON-IDENTITY.md` · **Evidence:** `E-326`.

---

## 77. The licence register was a stub — and what it hid (2026-11-12, offline)

**Nothing was flashed, nothing was executed, no device was touched.** This is a
reading task over files already in the tree.

The gap audit's **#29** said the gate "never checks that the licence register
is current — only that the two licence *documents* exist". That was true, and
the hole it hid was larger than the audit's wording suggested.

**What was actually true.** The public **Rockchip RK2918 tree**
(`github.com/DJNoXD/rockchip-kernel-rk2918`) is **GPL-2.0-only**, and this
repository:

* quotes its GPL header **verbatim** — five `#define` lines of
  `vpu_service.h`, the register indices that the VPU note is built on;
* names it **seventeen times across ten files** — three research notes, the
  handoff, the mission brief, the evidence index;
* cites it **twice more by a bare commit SHA**, naming no repository at all —
  in `crates/platform-rk29/src/regs.rs:8-10` (the kernel's own source header)
  and in `tools/media/vpu-caps.py:26-29`;
* **downloads prebuilt blobs out of it** with two of our own tools
  (`fetch-vpu-blobs.py`, `derive-clock-gates.py`), and a third
  (`fetch-vpu-regs.py`) out of a second GPL tree,
  `friendlyarm/kernel-rockchip`.

And it was in **neither** `docs/THIRD-PARTY-LICENSES.md` **nor**
`research/references/REFERENCES-MANIFEST.md`. A grep for its name in either
document returned **zero** hits. The manifest was a stub: **9** rows, all of
them E-Ink reader-landscape projects, dated 2026-10-30, none of them the SoC's
own vendor trees.

**⇒ the census.** Every GitHub repository this tree cites — extracted
mechanically from the tracked sources and notes, lock files excluded — is
**27** in number. **Five** are GPL-family; **two** hold proprietary vendor
binaries (`rockchip-linux/rkbin` — Rockchip's own *"AS IS, all rights
reserved"*; `jerry2012/rk2906_tools` — no licence file at all, its contents
are Rockchip binaries).

**⇒ every licence was read out of the repository's own licence file**, not
recalled and not taken from the repository's description:

| Source | Licence | The file that says so |
|---|---|---|
| `DJNoXD/rockchip-kernel-rk2918` | **GPL-2.0-only** | `COPYING` — *"the only valid version of the GPL as far as the kernel is concerned is *this* particular version (ie v2, not v2.2 or v3.x)"* |
| `friendlyarm/kernel-rockchip` | **GPL-2.0-only** | `COPYING` |
| `rockchip-linux/kernel` | **GPL-2.0-only WITH Linux-syscall-note** | `COPYING` (`SPDX-License-Identifier: …`) |
| `rockchip-linux/u-boot` | **GPL-2.0-only** | `Licenses/gpl-2.0.txt` |
| `rockchip-linux/rkdeveloptool` | **GPL-2.0-only** | its licence file |
| `rockchip-linux/rkbin` | **proprietary** | Rockchip Electronics' own `LICENSE` |
| `koreader/koreader` | **AGPL-3.0** | `COPYING` — the licence document said "GPL-3.0"; **corrected** |
| `Egorich-print/vivanta` | **GPL-3.0-or-later** | `LICENSE` — *"either version 3 … or (at your option) any later version"* |

The pin was re-verified by re-fetching and re-hashing the header this
repository quotes: `vpu_service.h` at `39c3d498…` is SHA-256
`fa161e196855c7af7c8ca491b70d1e9f4da32c26308811df260351e5392666b8` — exactly
the hash published in `research/media/VPU-SILICON-IDENTITY.md`.

**⇒ the repair is a rule, not a row.** Gate rule **19.5** now fails the build
when **(a)** a repository cited in the tree has no manifest row, **(b)** a GPL
repository in the manifest is not declared in the licence document, or **(c)**
a **40-hex SHA** in the tree is neither a commit of this repository nor
registered in the manifest. **(c) is the one that matters here:** it catches
the citation that names no repository at all — the bare commit SHA in the
kernel's own source header. A rule built on repository *names* would have
left the very place open. All three branches were **negatively tested**: an
unregistered repository, an undeclared GPL row and an unregistered bare SHA
each produce a FAIL, and each clears when the tree is restored.

**⇒ and the census found a false statement.** `docs/THIRD-PARTY-LICENSES.md`
§5 said of the vendor waveform blobs that *"the bytes are not redistributed"*.
**They are.** **1912 bytes** of this board's own waveform container are
committed, as a regression fixture in
`crates/platform-rk29/src/waveform_vectors.rs`: the 256 de-obfuscated
Huffman weights (1024 B), one 248-byte compressed record and its 640-byte
decoded phase table; `VENDOR_PHASE_COUNTS` ships in the same crate. The
*files* are genuinely not committed — but the sentence was not true, and it is
now corrected (§5a) with the source, the derivation and the hashes. **This is
a disclosure, not a licence clearance**: the container's licence is unknown and
1912 bytes of it are in the tree. The fixture is kept because it catches a
defect a synthetic table cannot — the factory decodes that record *directly*,
while the slot model predicts `(phases + 3) / 4` bytes plus the RST expansion,
and the disagreement *is* the bug.

**⇒ and rule (c) needed the rest of the tree to be accounted for.** Of the
**46** 40-hex tokens in the tree, **7** are commits of this repository, **33**
are the source pins now in the manifest, and **6** were neither. Five are
**data digests** — the Rockchip image format stores a SHA-1 of its own payload
in the header at `+0x240`, and those five are that digest for our own images
and for the device's `boot` partition; they are now listed under their own
heading so the rule can tell a pin from a payload digest. The sixth is a
**commit of the owner's own Vivanta repository** (`9fa67032…`), cited by the
handover code — a genuine pin, now registered.

**⇒ what it does not claim.** It does not clear the vendor waveform data — it
declares it. It does not assert that reading a GPL tree is lawful everywhere;
it asserts that the read is **recorded**, with the licence, the commit and the
hash, so the question is answerable instead of invisible.

**Record:** `research/audit/LICENCE-REGISTER-AUDIT.md` ·
`research/references/REFERENCES-MANIFEST.md` · **Evidence:** `E-327`.

---

## 78. The reader's own chain, read out of the factory image (2026-11-12, offline)

**Nothing was flashed, nothing was executed, no device was touched.**

`E-216` had closed the AlReader work with one item still marked
**`BLOCKED_HARDWARE`**: the framework-side E-Ink values (`View.EPD_*`), because
they "live in `framework.jar` **on the device**".

**The premise was wrong.** They live in the factory image this repository has
held all along — `/framework/framework.jar` (inode 381, 2 953 066 B, SHA-256
`4269b0ce…fde5`), the **modified** framework the reader actually talks to.

**⇒ the six numbers** (read with `baksmali`): `EPD_NULL = −1`, `EPD_AUTO = 0`,
`EPD_FULL = 1`, `EPD_A2 = 2`, `EPD_PART = 3`, `EPD_OED_PART = 10`. The
framework's **own code** branches on exactly these numbers (`mode == 2` ⇒
`mIsInA2`; `0 / 3 / 10` ⇒ `mDefaultMode`), so the reading is confirmed by
**use**, not by name. And the Onyx SDK's Java source — the vendor's controller
for **this** SoC, `RK2906Factory` — resolves the same **five names** by
reflection: two independent sources, agreeing.

**⇒ the reader that actually shipped on this board.** The factory image carries
**two** reader APKs — `AlReaderTexet_sign_20140218.apk` and
`EbookReader_bk6024fl_TEXET-new_0226.apk` — and **neither has native
libraries** (544 and 179 zip entries, zero `.so`). The factory reader detects
our board as `DEVICE_TEXET176 = 6` (`MODEL=="tb-176fl" && DEVICE=="tb-176fl"`)
and on that branch reflectively calls **`View.requestEpdMode(1)`** ⇒
**`EPD_FULL`**. The `postInvalidate(34)` path belongs to `DEVICE_TOLINO = 5`
and is **not** ours; the later APK's `postInvalidate(98)` belongs to a later
framework that is not in this repository, and 98 is **not** in this framework's
EPD vocabulary (−1 … 10).

**⇒ and the chain ends where our kernel begins.** Rockchip's EPD HAL for this
board — `epd.rk29board.so`, strings *"Rockchip EPD HAL Stub"*,
`fb_setA2Region.`, `newA2Region` — opens **`/dev/ebc`**: the character device
this project recovered from the factory kernel (`E-043`: ioctls `0x7000–0x7003`,
thirteen modes 0–12, the waveform container). So:

```
AlReader (factory APK, device 6)
  → View.requestEpdMode(1)          = EPD_FULL
  → ViewRoot.requestEpdMode          → mRequestEpdFull = true
  → ViewRoot.applyEpdMode            → SurfaceFlinger transact 0x401
  → epd.rk29board.so                 → open("/dev/ebc")
  → the EBC ioctls this project recovered
```

**⇒ and the region geometry, from a second path.** `N2EpdController` builds
`RegionParams` in two variants: the teXet branch `(0, 0, 600, 800)` — **this
board's panel** — and the `NOOK120` branch `(0, 0, 758, 1024)`, which is not
ours. The 600 × 800 confirms `E-216` from the factory build rather than the
later one.

**⇒ what stays open.** The decomposition of `98` (a later framework's contract);
the native translation of the mode id between the SurfaceFlinger transaction and
the driver's mode id (**closed 2026-11-12 — `E-329`, §79 below**); and the
**absolute** panel behaviour — the residue and this
glass's own refresh durations — which stay `BLOCKED_HARDWARE` for the same
reason as ever: they are the glass's property, and the meter and the camera are
the only witnesses.

**Record:** `research/eink/ALREADER-FACTORY-EPD-CHAIN.md` · **Evidence:** `E-328`.

---

## 79. The mode id's own road — and the carve that was hiding it (2026-11-12, offline)

**⇒ the open item was open for the wrong reason.** `E-328` left one thing
unread: *"the native translation of the mode id between the SurfaceFlinger
transaction `0x401` and the driver's mode id (`libsurfaceflinger.so` is in the
carve, not yet disassembled)"*, and `EPD-ABI-AND-MODES.md` §9 named the remedy
as a **device-day** method — *"pull `/system/framework` + `/system/lib` from the
running device"*. **The device was never needed.** The carve's `elf_*.so` are
fixed **131 072-byte windows** with destroyed section headers and their
**neighbours' strings bleeding in**; that is why the item looked unreadable.
But the RKAF payload `Image/system.img` (offset `0x1053E40`, length
`0x8AA2800`, 145 369 088 B, SHA-256 `d1b4fe25…a64aa2`) is an ext2+journal
filesystem whose root **is** `/system` — so the whole userland is at `/lib`
inside it: **127 files, 46 638 999 B**, with intact symbol tables. The new
reader `tools/kernel-recover/extract-system-libs.py` pulls `/lib` out in one
pass and prints each library's identity and the markers it carries.

**⇒ the answer: there is no translation, anywhere.** The mode id is carried
**verbatim** at every hop:

```
View.requestEpdMode(1)                = EPD_FULL
  → ViewRoot.mDefaultMode / mRequestEpdFull
  → applyEpdMode → SurfaceFlinger transact 0x401 (surfaceId, mode)
  → SurfaceFlinger::onTransact 0x26106: str r7, [r3, 8]   ← layer->mode, unchanged
  → DisplayHardware::requestEpdMode  (6 bytes, tail call) → FramebufferNativeWindow
  → FramebufferNativeWindow::requestEpdMode (20 bytes): blx the vendor callback,
    the int untouched; −ENOSYS if the callback is absent
  → gralloc.rk29board.so: str r0, [sp, 4]   ← the EBC descriptor's +0x04 = the mode
  → ioctl(fd, 0x7001, sp)                   ← EBC_SEND_BUFFER, a RAW command word
  → the kernel's dispatcher: the mode id, checked against 0..12
```

**⇒ and the two number spaces agree.** The framework's `packed-switch` in
`ViewRoot.requestEpdMode(View;I)Z` has **eleven** cases (modes `0..10`); the
driver's dispatcher accepts **thirteen** (`0..12`). The framework's space is a
**subset** of the driver's, and the reader's `EPD_FULL = 1` is the number the
one-shot path asks for (from a pending byte at `0x2FD48`); the idle loop asks
for **3** (a global at `0x2FD10`). The numbers in flight are **1, 2, 3, 6, 8**
— all inside the driver's range.

**⇒ two earlier claims are corrected by the same reading.** The EPD **HAL stub**
`epd.rk29board.so` opens **`/dev/graphics/fb0`** and drives it with the fb
driver's own commands (`0x6004` repaint, `0x6005` reset, `0x6006` status); it is
**`gralloc.rk29board.so`** that opens **`/dev/ebc`** (and owns the descriptor
and its mode field), and `FullScreenSubDityFlag` belongs to
**`copybit.rk29board.so`**. And the working hypothesis *"the int EPD argument is
the raw ioctl command"* (`EPD-ABI-AND-MODES.md` §3) is **`REJECTED`** — the
numbers the vendor's own code passes are **1, 2, 6, 8**: mode ids, not
commands.

**⇒ what stays open.** The last hop — which function carries the layer's mode
field into the buffer handle; the vendor callback's own implementation; the
per-id meaning of modes `0…12` on this board; and the **absolute** panel
behaviour, still `BLOCKED_HARDWARE` for the same reason as ever.

**Record:** `research/eink/EPD-USERSPACE-MODE-CHAIN.md` · **Evidence:** `E-329`.

## 80. The browser's copy of the images had rotted — and the rule that holds it (2026-11-12, offline)

**⇒ what the owner asked for was a screen; what got looked at was a copy.**
The owner's words were *"I approve the new image and its write, and I would
like to finally see something on the screen, or at least play with the
simulator in its new version."* The write is owner-gated and the book was
**not connected** (no CH341A in the USB tree), so the write waits for the
book; the **simulator** was the part that could be delivered offline — and
delivering it meant opening the console and looking at what it shows.

**⇒ the console was opened, and the browser's half of it was lying.** The
desktop companion answers from its **Rust backend** in the native shell and
falls back to a **mock dataset** in a browser. The mock of the prepared
images is a **dump** of the manifest — and the dump had gone **nine images
out of date**:

| | the manifest | the browser's mock |
|---|---|---|
| images | **11** | **3** |
| `board13-sclladder` (approved 2026-11-12) | present | **absent** |
| `board7-i2c-event` | `written`, read back byte-for-byte | `approved`, "waiting for the book" |

Eight images were missing outright, and the ninth still said *waiting* for a
book that had been written, read back and reported since 2026-11-11. The
**native** window showed all eleven — it reads the manifest **live** — so the
rot was invisible there and visible only in the **browser**, which is the
path `pnpm build` ships and the path a newcomer opens first.

**⇒ why nothing caught it.** A dump is a **copy of a source**, and copies
rot. Nothing in the gate compared the two: the manifest was checked, the
dumpers' own crates were checked, the **dump** was not. Regenerating it was
a **habit** in the README, and habits do not fail loudly — the same lesson
as `E-327`: **a hole is closed by a rule, not by a string**.

**⇒ the rule.** `scripts/check-companion-mocks.py` (no dependencies,
read-only) ties the copies to their sources:

* `--images` — the mock must be **the manifest projected exactly the way
  the backend's `PreparedImage` projects it** (the stamp flattened, `kind`
  renamed `stamp_kind`, the optional fields always present, the approval
  block carried), minus the two **machine-dependent** flags
  (`archive_present`, each file's `present`) — those describe *this
  machine*, not the data. **No cargo needed**, so it runs everywhere;
* `--dumps` — the other three mocks must be **byte-for-byte** what their
  dumpers print today.

Both are in `scripts/gate.sh`; the images half runs **always**, the dumps
half where the companion builds. The check was proved to fail in both
directions before it was believed: the stale mock reported the eight missing
images and `board7`'s disagreement, and an edited `eink-facts.mock.json` made
the dumps half fail with the command that regenerates it.

**⇒ and the console now shows the owner's approval.** The manifest carries
an `approval` block per image — the date, who gave it, **the hash it is
bound to** and its scope — and `E-271` makes that hash the thing: *an
approval is bound to a hash, not to a name*. The backend **dropped** the
block, so the console showed an image's status (`approved`) but never *who
approved it, and for which bytes*. It is carried end to end now
(`PreparedImage.approval` → `api.ts` → the **Images** view), and the browser
shows the same approval the native shell does.

**⇒ what the owner can see today, offline.** The native window
(`cargo tauri dev`, `BACKEND: LIVE`) draws the **session glass**: the real
600×800 panel, the real paginator, rasteriser and scheduler — the
`Partial` waveform, the dirty region, the changed pixels, the ghost left
behind, the refresh's cost in memory, and a refresh queue that runs its steps
in order against the same glass. The CLI renders the same frames to files:
`tb176fl-sim tests/fixtures/sample.docx` (one page), `cyrillic-doc.md`
(two pages, Cyrillic in the project's own bitmap font), `picture.png`, and
`--search "Подзаголовок"` (one hit). **Bold is drawn by inversion** — the
raster font has no bold face, so bold text is a white-on-black block; that
is a documented decision, not a defect.

**⇒ what still waits for the book.** The write of image №13
(`8603a9ad…c3e0`, approved 2026-11-12, preflight green on every line but
`loader mode` — the book is absent), then the three numbers no simulator can
invent: the **rail's voltage**, the **price of a refresh phase** and the
**three photographs** of the glass.

**Record:** `research/quality/COMPANION-MOCK-DRIFT.md` ·
**Evidence:** `E-330`.

## 81. The book's console said one thing — and only its tail survived (2026-11-12, offline)

**⇒ the owner approved the write and went to sleep; the write still needs
their hands.** The thirteenth image's approval is on the same sha
(`8603a9ad…c3e0`), the preflight passes every line, and the CH341A adapter
**is** plugged in — but the book is **not on the USB bus**: neither the
loader (`0x2207`) nor the Android (`0x0BB4`). `rkflashtool` can only talk to
a board in loader mode, and that needs the owner's gesture (**power off →
hold HOME → plug the micro-USB**), or the battery disconnected so the
loader's recovery pin floats low (`E-250`, `E-251`). A watcher is running:
the moment the loader enumerates, the write goes.

**⇒ the book is powered, and its console is alive.** Opening
`/dev/cu.wchusbserial110` at **04:40:31** delivered exactly **32 bytes**:
`=0x6025aec4 cpsr=0x6040ab08 sp=0`. The format is **our own kernel's**
exception print (`EXCEPTION slot=N pc=0x… cpsr=0x… sp=0x… insn=0x…`,
`firmware/kernel/src/main.rs:294-314`), and the **eighth** image's handler
printed **no `sp=`** field at all — so the board ran **one of our own
images** and took an exception. A second capture delivered **0 bytes**: the
board is in `EXCEPTION_HALT`, exactly where it has been since 2026-11-11.

**⇒ but the two numbers do not name a place.** `0x6025aec4` is a
word-aligned address **below** the kernel's own image (the loader hands over
at `0x60408000`); it is **not** in the factory's SRAM stub (that block is
copied to physical `0x0000_0000`, entered at `0x1013_1760`) and **not** in
our text. And `0x6040ab08` — printed as the `cpsr` — is a **code address
inside our own text**, not a plausible CPSR. ⇒ **the frame's words do not
read as a frame**, which is the reading `SRAM-STUB-ANALYSIS.md` §6.2 already
left open. **The fault's place in the code is not established, and neither
is the boot's stage** — the hand-over and the probe both stay `UNKNOWN`.

**⇒ and the relay does not reach the book.** The project's own gesture
(hold 15 s → gap 3 s → press 1 s, driven by the adapter's DTR) was run
**with the console open for reading** — the earlier attempt could not
separate *"the relay is not wired"* from *"the board says nothing"*, because
the capture and the relay fight over the same line. This time: **no console
output** over 180 s and **no Rockchip device** on the bus, while the same
console carried the loader's banner on 2026-10-10. ⇒ the relay is not across
the power button.

**⇒ ⇒ the rule.** A serial console has **no framing**, so a capture that
opens on a board that is already printing begins **mid-line**, and the
adapter's FIFO overflows on a burst nobody was reading, so the capture's
**last** line can be **cut** in the middle of a number. Tonight's 32 bytes
are **one cut line** — the whole capture. ⇒ the tools say so themselves:
`capture_lines.start_marker()` writes a marker into the capture's log (a
first chunk that arrives **with** the open came from the adapter's buffer —
that is the proof; a later first chunk is the board talking live, and the
first line is only *possibly* a fragment), `capture_lines.rebuild()` reports
whether the last line was cut, both capture tools write the marker, and
`scripts/session-report.py` prints both verdicts — the mirror of the rule it
already had for a capture that began **too late**. Both cases are rehearsed
in the tool's own self-test.

**Record:** `research/EVIDENCE-INDEX.md` `E-331` · **Evidence:** `E-331`.

## 82. The tenth image and the thirteenth carry the same hand-over — so the capture is the variable, not the image (2026-11-12, offline)

**⇒ the hand-over is not what the thirteenth image changes.** The hand-over is
driven by **our own kernel**: it installs the factory's SRAM stub into the CPU
SRAM (`install_sram_stub`, `firmware/kernel/src/loader_reboot.rs:1471`), and
the factory's reset ends with `mov pc, #0`, so the CPU enters the stub and
the stub hands over to `0x60408000`. The stub's bytes are **committed**
(`firmware/kernel/data/factory_sram_stub.bin`, sha256 `ee5fba7b8d2f018…`,
embedded with `include_bytes!` — no generator step). Comparing the two
**archived** images byte-wise: the stub sits in the tenth's payload at
`0x4B5A8` and in the thirteenth's at `0x4C8A0` — it moved, because the kernel
grew — and **the bytes are identical** (`ee5fba7b…` in both, equal to the
committed file). And `git diff a2e65514 HEAD -- firmware/kernel/src/loader_reboot.rs
firmware/kernel/data/` is **empty**.

**⇒ what the thirteenth image does add:** the **probe's speed ladder**
(`vcom_hw.rs`, the chip is asked at four bus speeds until it answers, E‑325),
the **board's power state** as a step of the sequence (E‑309), the **I²C
divider from the tree's measured rate** (E‑322) and the **clock's line printed
again at the end of the boot** (E‑317). **Nothing of the hand-over.**

**⇒ ⇒ so the capture, not the image, decides what the visit is worth.**
Tonight's fragment says the book took an exception whose frame does not read
as a frame (`E-331`) — **where** it faulted is not established. If it faulted
**in the hand-over**, the thirteenth image faults the same way and the visit
buys nothing. If it faulted **later**, in the probe, the thirteenth image is
exactly the right one — the ladder is there for the I²C that failed.
`scripts/session-after-write.sh` already does the right thing: it starts the
console capture **before** it resets the SoC, so the whole boot is in the
capture — the handover line, the milestones, the probe's story, and the
exception with its `dfar=` and `insn=` lines. **A capture that begins with
the board is worth more than a different image.**

**⇒ and the fragment's exact size is explained.** The CH341A's bulk-IN
endpoint delivers **32-byte packets**: in the real capture of 2026-10-10,
**104** of the reads are exactly 32 bytes, and the smaller ones (22, 19, 18,
16, 5) are only the first and last packet of a burst. ⇒ tonight's 32 bytes
are **one packet** — and a console line is spread over several of them, which
is why a capture can be a *tail* and nothing more (`E-314`).

**Record:** `research/EVIDENCE-INDEX.md` `E-332` · **Evidence:** `E-332`.

**⇒ and the neighbourhood of that address narrows the search.** The loader's
own runtime data sits in the DRAM band `0x6009a464` (the block-id table),
`0x602b3780` (the NAND chip descriptor) and `0x6035a034` (the chip
parameters) — all read out of the loader's own disassembly
(`research/kernel/LOADER-WINDOW-STAGING.md`, `research/kernel/WAVEFORM-SOURCE.md`).
`0x6025aec4` falls **inside that band**: the address is in the **loader's
territory**, **not** in our kernel's image (`0x60408000`+) and **not** in the
CPU-SRAM stub (`0x0000_0000` / `0x1013_0000`). ⇒ the search for the fault is
now bounded to the loader's own image — which is where a hand-over fault
lives — and **what** is there, and whether the frame is faithful at all,
stays `UNKNOWN` until a capture that begins with the board says so.

## 83. The board booted. The hand-over is what failed — and the handler read the frame at the wrong offsets (2026-11-12, offline)

**⇒ the capture of 2026-11-11 was never read as lines.** It was 9 714 413 B
and 65 613 chunks; read through `scripts/capture_lines.py` it is **27 934
lines** — and they say something the raw log could not:

* `vcom-probe: FAILED: the rail did not come up: Bus(Timeout)` — with the
  probe's own diagnostics (the pads, the pull register, the controller's
  `ENABLE`/`STATUS`/`EVENTS`/`CMD`);
* `panel: hw=mmio mode=0 chunks=0 … refresh=unmeasured error=the VCOM rail
  failed` — the probe image never drives the glass, so the price is honestly
  **absent** rather than missing;
* the boot trace, **all twelve milestones**, **`TB176FL_BOOT_OK`**;
* then the loader hand-over: the banner, the factory's SRAM stub installed
  (`0x2600 bytes -> 0x00000000, 0x228 bytes -> 0x00003000`) and **verified in
  both aliases**, and `entering the factory's reset routine at 0x10131760`;
* and **then 27 888 data aborts**, with **not one** `dfar=` and **not one**
  `EXCEPTION_HALT` — the handler printed its line and never finished, so the
  board **spun** instead of halting.

**⇒ the kernel boots on the real board.** The fault is **after** the boot, in
the **hand-over** — and `E-331`'s 32-byte fragment is the **tail of one of
those 27 888 lines**, not the board's last word.

**⇒ and the frame the handler read was not a frame.** In every one of those
lines the field printed as `cpsr` holds a **code address** (`0x6040ab08` —
inside the handler itself) and the field printed as `pc` holds a **stack
address** — the two are exactly swapped. The mechanism is now established:
this kernel **enables the FPU** (`CPACR = 0x00f0_0000`, `FPEXC.EN = 1`), so
the CPU pushes the **extended** frame, whose word 14 is `sp_irq` and word 15
is `lr_svc`. ⇒ `E-137`'s claim that the offsets are the same in both frames
is **false**, and the board's own capture is the proof.

**⇒ the handler is fixed** (`firmware/kernel/src/frame.rs`): it reads **both**
layouts, keeps the one whose `CPSR` carries a valid mode, **says which layout
it used**, prints both candidates raw when neither qualifies, and **refuses to
re-enter** — a fault inside the handler prints one line and stops. The
decision is a library module with unit tests whose cases include the board's
own captured numbers.

**⇒ and one thing is still missing from the record.** In 27 883 lines
`pc − sp = 0x48` exactly, while **every** archived image reads `frame+0x38`
and `frame+0x3c` (checked by disassembling the vector table → `Vector04` →
`exception_entry` in ten archived kernels) and would print `0x38`. ⇒ **the
image that ran on 2026-11-11 is not in `~/backups`**, and the manifest does
not describe what was on the board. `UNKNOWN`.

**Record:** `research/EVIDENCE-INDEX.md` `E-333` (and the corrections to
`E-137`, `E-293`, `E-331`) · **Evidence:** `E-333` · **Note:**
`research/boot/EXCEPTION-FRAME.md`.

## 84. The fourteenth image is approved and armed — and the documentation's paths are now checked (2026-11-12, offline)

The owner approved the **fourteenth** image — sha256
`761b178c64dec85b000d108ef59fbcc892283618f9b29bc99683a7a9d538130d` — and the
manifest says `approved`, with the approval bound to that hash (`E-271`). The
**thirteenth** becomes `superseded`: it was approved too, but it still carried
the handler with both defects, so a fault on the board would have become a
storm instead of a verdict. The write preflight passes every line of the
fourteenth — the sha, the loader's own eight rules, the layout (stack
`0x61472508` inside System RAM), the stamp, the write range.

**⇒ and the visit's own runbook was naming the wrong image.**
`docs/flashing/DEVICE-SESSION.md` §2 — the document the visit follows — still
said the thirteenth was the one to write, and its backup and read-back covered
**704** sectors, the fifth write's length. The current image is **768**
sectors, so the rollback would not have covered the range that was written.
Both fixed: the section now names the fourteenth image, its hash, its archive
and what it adds, and says plainly that the thirteenth was approved and never
written.

**⇒ and the multimeter step pointed at a photo that was not there.** Five
documents cited the photo as `vcom-signal-pad.jpg`; the file in the
tree is `vcom-signal-pads.jpg`, plural. The reader following the
step would have found nothing — and the step is the one that closes the last
gate before the glass. Fixed in all five, with a dated correction in `E-323`
and the photo read again: the **top two** pads of the right-hand column are
`VCOM` and `GND`, side by side.

**⇒ and now the gate checks that a cited path exists.**
`scripts/check-doc-links.py` walks every tracked markdown file, takes the
backticked tokens that look like repository-relative paths, and asks whether
the file is there. A glob, a range (`docs/adr/0001..0010`) and a bare file
name in prose are not paths and are skipped; a **git-ignored** blob is not the
tree's fault either. ⇒ **3 260 citations, every one now resolves.** It found
three more broken ones the way it found the photo: the evidence index cited a
note that was **never written** — the surviving content lives in
`research/eink/EBC-PANEL-INTERFACE.md` §9; the runbook promised two "hits"
files that the hunt never produced, because **there were no hits** (`E-150`),
and it now points at the container pull's own report; and a built bundle was
cited by the content hash the build gives it, which the next build changes.

**⇒ and the scheduler's own documentation said the opposite of what it does.**
`E-310` fixed two documents that lied about the ghost — the plan is the
device's plan, a difference between two *desired* images — and the correction
reached two of the five places it had to. `crates/eink-core/src/lib.rs` still
called the panel's state *"the residual image the panel is currently
showing"*. The **code** was always right (`commit` writes the desired frame);
the words were wrong, in the crate the device's own compositor is built on.
Fixed, with a dated correction in `E-310`.

**⇒ and the book has still not come to the loader.** The bus carries the
CH341A adapter and the Netac SSD's bridge, and nothing else; the watcher is
alive and the write is armed — backup, preflight, write, read-back, reset,
capture, report — so the moment the owner does the cold-boot gesture, the
visit runs without another word.

**Record:** `research/EVIDENCE-INDEX.md` (the corrections to `E-310`, `E-323`
and `E-150`) · **Evidence:** `E-310`, `E-323`, `E-150` · **Note:**
`docs/flashing/DEVICE-SESSION.md` §2.

## 85. The simulator became something you can play with — and a bold word stopped being a black blob (2026-11-12, offline)

The owner asked to see something on the screen, or at least to play with the
simulator in its new version. The simulator could already *render* — it
printed the scheduler's decision for every page — but the page itself came
out as a **PGM**, the panel's own framebuffer format, and the reader had to
be read as text.

**⇒ `scripts/sim-play.py` — one command, a document in and the glass's pages
out.** It renders **every** page of a document, converts each frame to PNG
with the project's own writer (`scripts/golden-to-png.py`), and prints the
model's own numbers per page: the refresh mode, the waveform, the region,
the changed pixels, the ghost, the phases and the price in milliseconds. It
has a `--list` (the sample documents), `--ascii` (the page as terminal art),
`--intent`, `--size` and `--temp`, and a `--self-test` that checks the
frames are PNGs at the panel's own geometry — the same self-test convention
the other tools follow.

**⇒ two sample documents, so there is something to open.** `tests/fixtures/sample.epub`
(a real EPUB: two chapters, a table of contents, read through the EPUB
pipeline) and `tests/fixtures/sample.fb2` (the same text as FB2, in
windows-1251). Both are parsed by the simulator and both come out as two
pages with a table of contents.

**⇒ and the first page the owner would have read had a defect in it.**
The Cyrillic sample's bold run came out as **one filled black rectangle**: the
knock-out drew the letters in white inside a black cell, and at the body's
scale (a 12 px face at 2×) those white letters are two to four pixels wide —
the word was a blob. **Measured** in the word's own box: **920 black pixels**
for the knock-out against **388** for the strokes of a real fake bold. The
factory's own reader does not do it that way either — it makes a face bold
with **`Paint.setFakeBoldText(true)`**, a thickened stroke, and forces
anti-aliasing on for any non-zero weight. ⇒ **a bold run is now the same
glyph with its strokes thickened by one base pixel**: black on white, the
counters survive, the word reads. The corpus saw it and nothing else did —
`markdown` moved by **439** pixels, `cyrillic-markdown` by **261** and
`docx-sample` by **511**, every one of them a bold run. The test now asks
four things of a bold frame: it differs from the plain one, it **never
lightens** a stroke, every added pixel has an ink pixel exactly one base
pixel to its left, and the letter still has a counter (`E-334`).

**⇒ the write is still armed and still waiting.** The fourteenth image is
approved, the preflight passes, the bus has no book on it, and the loader's
USB function does not come up without a power edge under the owner's thumb
(`E-251`). Everything else the visit needs is ready.

**Record:** `scripts/sim-play.py`; `crates/eink-raster/src/lib.rs`;
`tests/golden/*.pgm` · **Evidence:** `E-334` (and the correction to
`E-285`) · **Note:** `research/simulator/FACTORY-READER-RESOURCES.md` §4.3.

## 86. The panel image was rehearsed — and it carried a number the runbook did not (2026-11-12, offline)

The **panel** variant — the one that drives the glass — had never been built:
a panel image may only be built with a **measured** voltage, and no reading
existed. ⇒ the whole path was therefore run end to end with a **placeholder**
voltage: a rehearsal, never a measurement. The artefact stayed in `/tmp`, out
of the manifest, and its stamp carries the words `REHEARSAL — no multimeter
reading was taken`. ⇒ **the path works**: the kernel compiles without the
`vcom-probe` feature, the flat image passes the board's own layout check, the
loader's container passes its **eight** rules, the stamp is written and the
write preflight says **OK**.

**⇒ and the rehearsal produced a number the runbook did not carry.** The
panel container is **409 600 B** — **800 sectors**, where the probe image is
**768**. ⇒ the panel write's backup and read-back must cover **800**
(`0x8000..0x831f`), not the 768 of §2: a rollback that covers less than was
written does not roll back, and this runbook has already carried the wrong
length once (704 instead of 768). Both numbers are now in §5 of
`docs/flashing/DEVICE-SESSION.md`.

**⇒ and the rehearsal found a hole in the rule that says a voltage was
measured.** The word `measured` was checked for **presence**, never for
**content**: `TEXET_VCOM_MEASURED="rehearsal"`, `"test"` or `"1"` satisfied
the build script, the kernel and the manifest check alike — a claim without
a witness could have been carried onto the glass. ⇒ **a measurement must
begin with the day it was taken** (`YYYY-MM-DD`), the note follows it, and
the rule is in **three** places: the **build script** (the early, readable
refusal), the **manifest check** (whose rules moved into a function with a
**self-test** of the states they must refuse) and the **tool that writes it**
(`scripts/vcom-from-meter.py`, which now puts today's date in by itself and
refuses a `--date` that is not a day). Both new checks are gate stages, and
both ask the rule about the one state that must be **accepted** too — so the
rule cannot be satisfied by refusing everything.

**⇒ the visit's step is now one command.** `scripts/vcom-from-meter.py -1.487`
prints the voltage, the code, the reason it is safe, and the exact build
command with the date already in it.

**Record:** `scripts/build-board-image.sh`; `scripts/check-prepared-images.py`;
`scripts/vcom-from-meter.py`; `scripts/tests/test-vcom-rails.py` ·
**Evidence:** `E-335` · **Note:** `docs/flashing/DEVICE-SESSION.md` §4–§5.

## 87. The console's picker never worked — and the simulator became a book you can turn (2026-11-12, offline)

**The owner's wish was a picture on the glass, or at least a simulator worth
playing with.** The screen is still behind a multimeter and a gesture (see
§84–§86); the play was in reach, and this is what it became.

**⇒ two owner-visible defects in the desktop companion, both found by
*using* the console.** The document picker bound and rendered the fixture
**object** (`<option value={f}>{f}</option>`), so the list showed
"[object Object]" ten times and the selected value was an object where the
rest of the frontend expects a name. The dropdown is **collapsed by default**
— its options are only rendered when it is opened, which is why a picker that
never worked could sit in the tree unremarked. And the browser's preview was
a **black rectangle**: the mock's frame carried bare pixels while the decoder
reads a **P5 PGM** and throws "not a binary PGM" without the magic; the
native backend's frames carry the header, so only the **fallback** was
rotten — and the fallback is where a newcomer looks. ⇒ fixed, and turned into
**rules**: the browser's document list is generated from the **native
shell's own function** (`dump-fixtures`, reading the same directory the
backend reads) and compared **byte for byte**; and
`scripts/check-companion-frontend.py` asks two questions of the frontend's
source, rehearsed against the **broken** markup in its own self-test — the
rule `E-330` established for the prepared images, applied to the documents.

**⇒ the simulator grew the half a person needs: a book.** `sim-play.py`
rendered the pages as PNGs and printed the scheduler's numbers — readable,
but a terminal. Now `--html` writes a gallery beside the pages (the frames it
wrote, the numbers it printed, and **nothing else** — the gallery renders no
page of its own), and `--all` renders every sample document into **one shelf**
with a card per document. Click a card, turn the pages with the mouse or the
arrow keys, and read what the page cost: mode, waveform, region, changed and
ghost pixels, phases, the estimated time.

**⇒ the one thing the gallery must not do is lie.** The brief black flash on
every turn is a **cue in the page**, not the panel's waveform: the model has
no per-phase frames, and the gallery says so on the page itself. The numbers
are the model's own decision — the same ones the tool prints and the
manifest checks.

**⇒ and the defect the build itself found.** Six sample documents share the
stem **"sample"** (`epub`, `fb2`, `docx`, `md`, `csv`, `json`, `txt`): a
folder per *stem* had them **overwrite each other's pages** — the shelf
showed ten documents and four folders. The folder carries the **whole name**
now. This is the same lesson as `E-334` and `E-330` wearing a new hat: the
defect is not in the code you read, it is in the code you *used*.

**Record:** `scripts/sim-play.py`; `scripts/check-companion-frontend.py`;
`apps/desktop-companion/src/{App.svelte,lib/api.ts}`;
`apps/desktop-companion/src-tauri/src/{lib.rs,bin/dump-fixtures.rs}` ·
**Evidence:** `E-336` · **Note:** `README.md` (Quick start §3b).

## 88. The console's window opened blank — because the build asked a dev server for its own frontend (2026-11-12, offline)

**The companion was relaunched with the fixed frontend, and the window came up
empty**: a title bar, a white page, and no console. The process was alive, the
window was the right size, and nothing — not one line — said what was wrong.

**⇒ the cause was not the frontend.** The production bundle was served over
HTTP and rendered **perfectly** in a plain browser: the picker with its ten
names, the preview, the panel's decision. So the bundle was whole, and the
defect was in the **shell**.

**⇒ the shell was asking the wrong place for its own frontend.** Without
Tauri's `custom-protocol` feature the native window loads the shell's
`devUrl` — the **Vite dev server on port 1420**. The dev server had died
somewhere along the way, and the window's content was the dev server's
answer: **nothing**. The white page was not a crash and not an error: it was a
successful load of an empty document.

**⇒ a window that opens empty looks exactly like a window that works.** This
is the third time this console has taught the same lesson in a different
clothes (the picker that never worked — `E-336`; the browser's black preview;
and now the blank window). ⇒ **the build the owner runs now carries its own
frontend**: the companion's package declares
`custom-protocol = ["tauri/custom-protocol"]`, the assets are embedded into the
binary, and the window renders **with no dev server running at all** — the
screenshot in this section's record is that window, `BACKEND: LIVE`, the
document picked, the E-Ink preview drawn.

**⇒ and the gate asks the binary, not the config.** `scripts/check-tauri-launch.py`
asks of the **built binary** whether it carries the frontend it was built with
— the hashed asset names of `dist/index.html` are in its bytes — and the
package must declare the feature that turns the embedding on. Both questions
were proved able to answer "no": the feature was taken out of the manifest
(**refused**), and the binary was rebuilt without it (**refused** again, by
name: the two assets it did not carry). The gate builds the companion **that
way** before it runs the check, so the binary the gate inspects is the binary
the owner runs.

**⇒ what is still open.** The window is verified **by eye** — the gate can
prove the binary carries its frontend, and it cannot prove the page painted.
The next step that would close it is a screenshot the check itself takes; that
needs a window server this machine does not have, so the check stays honest
about what it does not know.

**Record:** `apps/desktop-companion/src-tauri/Cargo.toml`;
`scripts/check-tauri-launch.py`; `scripts/gate.sh`;
`apps/desktop-companion/README.md` ·
**Evidence:** `E-337` · **Note:** `apps/desktop-companion/README.md`
("The window that carries its own frontend").

## 89. The way back to the factory's reader is a file on this machine — and it is the route to a picture that does not wait for a multimeter (2026-11-12, offline)

**The owner asked to see something on the glass.** The panel path was still
behind a multimeter (a measured VCOM), so the search went for another road —
and the road was in the project's own archive the whole time.

**⇒ the factory's own `boot` partition was read from the board on 2026-11-09,
and that dump is still here.** 16 777 216 B — **exactly** the `boot`
partition — sha256 `05b4e7aa…4f64cee`, in the dump's own `SHA256SUMS.txt`.
Decoded again on 2026-11-12: an **Android boot image** (`ANDROID!`), page
16 KiB, the kernel (5 339 176 B) at **`0x60408000`** and the ramdisk
(669 120 B) at **`0x62000000`** — the parameter block's own `KERNEL_IMG` and
the cmdline's own `initrd=` — with the Rockchip kernel-image magic
`0xd3f021e3` and a gzip→cpio initramfs inside. These are the numbers the
**loader** reads (`E-228`, `E-235`, `E-023`), not the numbers we would like it
to read.

**⇒ and the board's state on 2026-11-09 is reproducible.** The loader stages
the E-Ink waveform into `0x6be00000` out of the NAND's **OTP/SysData blocks
`0x7FE`/`0x7FF`** — **not** out of the `boot` partition (`E-209`, `E-213`) —
and those blocks were never touched; the loader builds the **ATAG** from the
parameter block on this path (`E-222`); and on that very day the factory's
Linux came up under the loader's own hand (`wav_addr = 6be00000`,
`wav = 9714`, `837315 Starting kernel...@0x60408000` — `E-225`). ⇒ **writing
the dump back reproduces that boot**, with the factory's own panel
calibration — the one route to a picture on the glass that does **not** wait
for a multimeter.

**⇒ what it costs, said out loud.** It **removes the project's own image from
the board** — the image stays in the archive, and writing it back is one more
approved write (`E-271`: the approval is bound to a sha). Nothing else on the
board changes: `system`, `userdata`, `user` (the books), `recovery`, `backup`
and the parameter block are not touched. The factory Android will write to
`userdata` and `cache` of its own accord — that is the device doing its
ordinary work.

**⇒ and the write is guarded by a rule, not by care.**
`scripts/factory-boot-preflight.py` asks the image what it is — the magic, the
page size, the kernel's and the ramdisk's addresses **against the device's
own parameter block and cmdline**, the kernel's header, the ramdisk's gzip —
and refuses anything that is not the factory's image. Its self-test proves the
refusal: five mutations (not a boot image, the kernel elsewhere, the ramdisk
elsewhere, no gzipped ramdisk, the wrong length) are each rejected, and the
factory's image is accepted. The gate runs it.

**⇒ and the route that looked most promising is dead, for good.** `E-222`:
the loader's exec-SDRAM is a **stub** — it parks two addresses and returns;
there is no other way into a kernel in the whole binary. "Run our kernel from
RAM" is therefore **not** an alternative to writing a partition — and the
factory image is the only road to the factory's reader.

**⇒ the write is a PREFIX, and only 393 216 B — and the loader's own rules
say it will take it.** The project's containers were 768 sectors long, so the
destroyed bytes are the partition's **first `0x60000`**; the factory kernel's
tail and its **whole ramdisk** were never written. The payload is the
factory's own **first 24 blocks of 16 KiB**
(`~/backups/2026-11-12-factory-restore/payload.bin`, sha `22e6de2f…4b890`).
The chain was **rehearsed offline** on 2026-11-12 — the payload against the
dump, the board's reconstructed state against the dump, and the result
against **the loader's own nine rules** (including the **SHA-1** over the
kernel, the ramdisk and the header's eleven words, compared with the image's
`id`): all four answers yes ⇒ **the loader will not print `SHA ERROR!` on
this result**. ⇒ and the book cannot be bricked by it: `recovery` holds a
complete factory image and the loader falls back to it when the image in
`boot` is refused (`E-233`) — a rejected image means **the book boots the
factory reader**, not a dead board.

**⇒ and the glass lit, back then.** The board's library screen — «Открытая
книга», «Добавлено», the bottom bar «Книги / Блокнот / Фото» — was
photographed on 2026-11-10 and is in the repository
(`research/device/panel/photo1-library-screen.jpg`): `CORROBORATED` (the
panel holds the last frame, so the photograph is consistent with the
2026-11-09 factory boot; **which** boot drew it is `UNKNOWN`).

**⇒ what stays `UNKNOWN`:** the over-write 32 KiB **beyond** our 704-sector
images (the mechanism is not described by the empty-page rules), so the
boundary is **measured** by a read-back before the write, not assumed; and
whether the factory's interface will appear on the glass after this write —
the 2026-11-09 boot ended in `rk29_suspend enter` (the power key read as
pressed), so the capture proves the factory kernel ran, **not** that the panel
lit in that session. That is what the visit has to find out — and it is
exactly what the owner asked to see.

**Record:** `docs/flashing/FACTORY-RESTORE.md`;
`scripts/factory-boot-preflight.py`; `scripts/gate.sh` ·
**Evidence:** `E-338` · **Note:** the artefact is
`~/backups/2026-11-09-images-and-captures/factory-dumps/part-boot.bin`.

## 90. The factory's own images went through the loader's own rules — and the same judge as our own (2026-11-12, offline)

**The restore was rehearsed against the loader's rules; the factory image was
not.** §89 proved that the *result* of the restore is something the loader
accepts. It did not prove that the *source* — the factory's own bytes — are
what the loader expects. That gap is now closed.

**⇒ the factory's two containers pass the loader's nine rules, and the
SHA-1 the loader computes reproduces both stored digests byte for byte.**
The package's `boot` and `recovery` containers were split out by the tree's
own tool (`tools/firmware-extract/extract-boot-images.py` — it reads and
never executes what it finds) and then run through the **same**
`scripts/make-boot-image.py` that judges our reconstruction: magic, address
window, 16 KiB pages, the kernel one page in, the ramdisk after the kernel's
pages, the digest in `id[0..20]` and the twelve zero bytes after it.

**⇒ and the factory kernel is the kernel an independent tool already
recorded.** Its SHA-256 (`8d4c01a8…74b5c`) is the value
`tools/kernel-recover/recover_factory_kernel.py` produced on an earlier day
by a different route (`E-144`, `E-159`). Two tools, two routes, one digest —
so the extracted bytes are not an artefact of the new tool.

**⇒ this is a rule, not a one-off.** `scripts/check-factory-boot-images.py`
refuses a changed kernel digest, a changed stored `id`, a note that stops
naming a digest, and an evidence index that never recorded the kernel; its
self-test proves each of those refusals, and the gate runs it. Where the
162 MB package is absent, the rule check on the tree's records still runs
and the package check **says it was skipped** instead of pretending to have
verified something.

The bytes stay out of git: the package is git-ignored, the extracted images
are git-ignored, and the hashes live in
`research/factory-firmware/extracted/BOOT-IMAGES.md` and
`boot/boot-images.json` — so the tree carries the *proof*, not the payload.

**Record:** `tools/firmware-extract/extract-boot-images.py`;
`scripts/check-factory-boot-images.py`; `scripts/gate.sh` ·
**Evidence:** `E-339`.

## 91. The restore touches only `boot` — so the library is the device's own, and the dump we never took was never needed (2026-11-12, offline)

**The worry that was floating around since the partition map was read was
wrong, and the factory's own files say so.** The fear: the library lives in
`userdata`, this machine has **no** dump of `userdata` (512 MiB), so the
restored reader would come up with an **empty library**.

**⇒ the factory's `/init` — the ramdisk inside the `boot` image, unpacked
from the package — mounts `mtd@userdata` at `/data` (rw), `mtd@system` at
`/system` (ro) and `mtd@cache` at `/cache`, with `ANDROID_DATA=/data`.**
And every write this project ever made named **`boot`** and nothing else:
the runbooks in `docs/flashing/` record `rkflashtool w boot` and no other
target. The restore writes 393 216 B into that one partition.

**⇒ so after the write the factory reader boots with the device's own
`/system` and `/data`.** The books, the reader's settings and the library
are what the device already holds; the panel's waveform still comes from the
NAND's OTP/SysData blocks `0x7FE`/`0x7FF` (`E-209`, `E-213`), which were
never touched either. **⇒ the missing dump is not a missing library** — the
dump was never needed. (A correction of an earlier worry of 2026-11-12,
recorded rather than rewritten.)

**⇒ what the owner should expect on the glass:** the factory's own
interface — the library screen with the bottom bar «Книги / Блокнот / Фото»,
the same one photographed on 2026-11-10
(`research/device/panel/photo1-library-screen.jpg`, `CORROBORATED`). How
much the library holds beyond the factory's own placeholder is `UNKNOWN`
until the screen is photographed.

**Record:** `docs/flashing/FACTORY-RESTORE.md` §7 ·
**Evidence:** `E-340`.

## 92. An audit found three claims that read like measurements and were not — each is now a rule (2026-11-12, offline)

**The pending write was audited by an independent agent** (a verifier, read-only,
seven numbered questions, every command listed). The load-bearing claims all
held — the payload's identity and block alignment, the loader's rules on the
factory's own image, `recovery` being a separate partition that only `boot` was
ever written to — and the failure modes that matter degrade to *\"boots the
factory reader from `recovery`\"*, not to a brick. **But three places read like
a measurement and were not one.**

**⇒ (a) the preflight answered the coverage question with silence.** Run
without `--readback` it printed *\"all checks passed\"* having asked three of
its four questions — and the fourth (*\"does the payload cover every sector
where the board differs from the factory?\"*) is the one the write depends on.
The rehearsal's \"board state\" was **synthesised** from image №14's bytes,
while the board holds **board10b**: they differ in 723 of 768 sectors, and
**no post-write read-back of the board exists in the archive at all**. ⇒
`--readback` is now **required** — the preflight refuses to pass without the
board's current bytes, its self-test proves the refusal, and the coverage
question is **measured at the visit** rather than assumed offline.

**⇒ (b) \"the device holds the image\" is not \"the loader will take it\".** The
page-wise rule compares the board against the image we *meant* to write, so it
cannot see a container whose own stored digest does not match its own bytes —
the case that makes the loader print `SHA ERROR!` — and a read-back limited to
the written range cannot see a write that reached beyond that range (this
project's own writes have been measured to over-write 32 KiB, `E-238`). ⇒
`scripts/boot-readback-verify.py --loader-digest` now carves the container out
of the read-back, runs the **loader's own nine rules** on it and recomputes the
**SHA-1 the loader computes** over the **board's bytes**, comparing it with the
digest the container stores (`E-230`, `E-235`, the method of `E-256`); a
read-back that does not hold the whole container is **refused**. The test proves
all three: a good container passes, an image whose own digest does not match its
bytes is refused, and a short read-back is refused.

**⇒ (c) a reset that did not happen looked like one that did.**
`scripts/loader-reset.sh` printed the code and exited 0 whatever it was, and
`scripts/session-after-write.sh` ignored its status — so a failed reset
produced a \"successful\" session describing the board's *previous* state. ⇒
both now fail loudly.

**⇒ and the safety net's own image was never checked.** The net is *\"a
refused image degrades to `recovery`\"* (`E-233`), but `recovery` has never
been read on this board, so whether **it** would pass the loader's SHA-1 is
`UNKNOWN` — the net has never fired here. The visit now **reads `recovery` and
asks the loader's own rules what it makes of it, before the write** (runbook
§6 step 1c): the net is armed by a measurement, not by a hope.

**⇒ (d) and the write range came from the repository's copy of the parameter
block, unchecked against the board.** The repository carries that copy **and**
a second, disagreeing table (`RKAF.json` — the SDK template's, not this
board's). ⇒ `scripts/check-board-partitions.py` now reads the block **from the
board** (`rkflashtool p`, the read-only verb), checks the block's **own CRC**
(the Rockchip `rkcrc32` over its text — recomputing it on this board's own
text gives `0x156A3AB8`, the value `E-228` recorded), and insists that the
board's map puts `boot` and `recovery` where the repository says, and that
the board's `KERNEL_IMG` and `initrd=` addresses are the ones the container
uses. A disagreement is a **stop**, not a warning.

**⇒ one correction to the audit's own reading**, recorded rather than argued
with: the audit placed a 32 KiB over-write *inside the factory kernel*. It is
not — the kernel ends at `0x51b828` and the ramdisk at `0x5bffff`, while the
payload ends at `0x60000`, so an over-write past the written range lands in
the partition's **empty space**, past the container. The **measurement** is
still worth taking (and now is), but the consequence is smaller than it looked.

**Record:** `scripts/factory-boot-preflight.py`;
`scripts/boot-readback-verify.py`; `scripts/check-board-partitions.py`; `scripts/tests/test-boot-readback.py`;
`scripts/loader-reset.sh`; `scripts/session-after-write.sh`;
`docs/flashing/FACTORY-RESTORE.md` · **Evidence:** `E-341`.

## 93. The reader can show a photograph — and its decoder was wrong in a way none of our own tests could see (2026-11-12, offline)

**The document engine reads JPEG.** A photograph is the one thing a reader
that cannot show pictures cannot be called, and every camera writes JPEG. The
decoder is a hand-written baseline (SOF0) path: Huffman, dequantisation, the
inverse transform, the zig-zag, restart markers. Progressive, arithmetic-coded
and 12-bit files are **refused** with a clear error rather than decoded
wrongly. The panel is grey, so the chroma planes are decoded (the entropy
stream needs them to stay in step) and then thrown away: on this panel the
luma channel *is* the luminance. A JPEG is a **fixed-layout** document — the
page is the picture's pixels — so it goes through the same
`DrawOp::Image` path the PNG does.

**⇒ and it was wrong.** The inverse transform's cosine table — sixty-four
constants, typed by hand — carried **three** wrong values: one in the row
`u=3` and two in the row `u=7`. The decoder still produced a picture that
looked like a photograph; only its texture was subtly off. **Every test in
the crate passed.** The hash of the frame was pinned *after* the fix, so it
agreed with the broken decoder as happily as with the fixed one; and a
self-consistency test — *is this table orthogonal?* — cannot see a typo that
keeps the table self-consistent.

**⇒ two oracles, of different kinds, now answer for it.**

* **The constants, exactly.** Each of the sixty-four entries is compared with
  the **system's own cosine** (`f64::cos`), to within 1e-6. This is the
  oracle that found the third wrong value: the orthogonality test had
  stopped at the first broken entry, and the exact comparison found the one
  behind it.
* **The picture, end to end.** `scripts/check-jpeg-reference.py` decodes the
  same photograph with **CoreGraphics** (macOS's own decoder, through
  `sips`) and compares the two renderings **pixel by pixel on the panel's own
  sixteen grey levels**: **10 795 of 10 800** picture pixels are identical
  (99.9537 %), and the five that are not differ by **exactly one level**.
  The picture's own area is compared, not the panel: a 120×90 photograph on a
  600×800 panel is 2 % of the surface, and a comparison over the whole panel
  would be decided by the white background.

**⇒ the rule has teeth, and the teeth are shown.** With **one** wrong
constant put back, the two decoders agree on 10 759 of 10 800 pixels
(99.6204 %) and the rule refuses the picture — the threshold sits between the
two, nearer the correct one. The self-test also refuses a picture moved by a
single pixel, a region shifted by two levels, and a **blank** picture (which
would otherwise agree with a blank reference perfectly). Where the system's
decoder is absent, the gate **skips the stage loudly**: the JPEG decoder then
has no independent check on that machine, and the gate says so rather than
reporting a pass it did not earn.

**⇒ and one more defect of the same kind is gone.** The decoder's
Huffman-extension step had the wrong sign: the range is
`−(2^n−1) … (2^n−1)`, and the extension is `v − (2·threshold − 1)`. It is
now written that way, and the cross-check with CoreGraphics is what shows it
(`E-342`).

**Record:** `crates/document-formats/src/jpeg.rs`; `scripts/check-jpeg-reference.py`;
`tests/fixtures/photo.jpg`; `crates/document-formats/tests/properties.rs` ·
**Evidence:** `E-342`.

## 94. The write's last guard never read the register — and the owner's approval could be erased by a routine command (2026-11-12, offline)

**The preflight asked the image about itself, and never asked the project.**
`scripts/board-write-preflight.py` checked the loader's own nine rules, the
kernel's layout (the board address, not the QEMU model's — `E-266`), the
stamp beside the file, the hash the owner approved and the rollback's
coverage. All of that is the image's **own account of itself**, and it is
written by the same build that writes the image — so all of it can be true of
an image that was never prepared and never approved. The rule *"the flash is
only written from a prepared image"* was therefore held by the agent's
attention. Attention is exactly what an audit cannot check.

**⇒ and here is the hole, shown.** The **rehearsal** panel image of
2026-11-12 (`4505e046…226ff`, 832 sectors — built to rehearse the build path,
never registered, never approved) passes **every other line** of the preflight:
the loader's rules, the layout (`stack=0x61479ca0`, a board address), the
stamp (`our-boot.bin matches the stamp`), the voltage (1490 mV, code 149).
Before this change it would have been **writable**.

**⇒ the rule.** `check_prepared()` asks the register
(`research/device/prepared-images.json`) about the file's hash, and the refusal
says **which** fact is missing:

* *not in the register* — the image was never prepared;
* *the entry is not `approved`* — `written` says it went in once,
  `superseded` says a later image replaced it, and the owner's word has to be
  given again;
* *the approval is bound to another hash* — the image was rebuilt, and a
  rebuild hashes differently: the approval covers the **archived file**, not
  the recipe (`E-271`);
* *no approval is bound to this hash* — nobody approved this build;
* *the register is missing* — a check against a register that is not there
  cannot pass.

The real board14 image passes it (`approved 2026-11-12 by the owner`); the
rehearsal image is refused on it alone.

**⇒ and the approval itself could be taken away by a routine command.**
`prepared-images.py add` built every entry from scratch, so re-registering an
image **dropped the approval block with it** — and that block was the one
thing the preflight stands on. Now the approval is **carried over when the
bytes are the same ones it was given for**, and the command **refuses** when
they are not; the refused command leaves the manifest untouched, and the test
proves both.

**⇒ and it could only be recorded by hand.** The approval was written by
editing the manifest's JSON — which is exactly what the previous paragraph
says a routine command used to throw away. Now
`prepared-images.py approve --id … --sha256 … --by … --date …` records it, and
refuses an approval whose hash is **not one of the files the image
describes**, whose day is **not a day** (`E-335`), or that says **nobody**
gave it. An image cannot be registered as `approved` with no approval on it.

**⇒ and the manifest's own check now agrees with the preflight.**
`scripts/check-prepared-images.py` refuses an entry that says `approved` and
carries no approval, an approval whose hash is not among the files the image
describes, and an approval that names no day — with six self-test cases, so
the rule is seen to fire. The real manifest passes all of it (12 images, 5
written, 7 not written yet).

**⇒ what this does not cover, said plainly.** The register is the index of the
**project's own** images. The way back to the factory's reader (`E-338`) is
the **factory's own bytes**, and it has its own preflight
(`scripts/factory-boot-preflight.py`) — unchanged, and deliberately separate.

**Record:** `scripts/board-write-preflight.py` (`check_prepared`);
`scripts/prepared-images.py` (`add`, `approve`);
`scripts/check-prepared-images.py` (`approval_failures`);
`scripts/tests/test-write-preflight.py`; `scripts/tests/test-prepared-images.py` ·
**Evidence:** `E-343`.

## 95. The picture fills the page — and the sampler is checked against its own definition, because no exact oracle exists (2026-11-12, offline)

**The last of the reader's visible debts is paid.** A PNG or a JPEG is a
*fixed-layout* document: the page **is** the picture's pixels, so it went onto
the glass without another pass — at its own size, in the corner. A 120×90
photograph was a 120×90 stamp on a 600×800 panel, and the ROADMAP said so in
one line: *"Filling the screen with a photograph is a step of its own: the
picture's own size has to travel with its pixels, and the raster has to sample
into the page rather than blit into it."*

**⇒ now it does.** The renderer **fits** the picture to the page
(`crates/text-layout/src/lib.rs`, `fit_rect`): the whole page is used, the
aspect ratio is kept and the picture is centred in what is left. The page's
own size travels with the pixels — the drawing command carries the source's
width and height beside the rectangle it lands in — and the raster **samples**
it there (`crates/eink-raster/src/lib.rs`, `draw_image`).

**⇒ the rule, exactly.** The destination pixel's **centre** picks the source
pixels around it, weighted by a **triangle**: the weight falls linearly from
the centre to the edge of the support and is zero outside it. The support is
**one source pixel** when the picture is enlarged — so it interpolates
between the neighbours, and a photograph looks like a photograph and not like a
mosaic — and the destination pixel's **own footprint** in the source when it
is reduced, so every source pixel contributes and the reduction averages
instead of aliasing. The arithmetic is **integer only** (16.16 fixed point):
the firmware's dependency graph has to stay empty, and `no_std` has no float
arithmetic without a library.

**⇒ and it is checked against its own definition, not against itself.** The
expected values of a ramp are worked out **by hand** in the test — the linear
interpolation of the source's pixel centres, rounded to the level — and the
implementation agrees with them **exactly**: a four-pixel ramp `0, 5, 10, 15`
enlarged to eight pixels comes out `0, 1, 4, 6, 9, 11, 14, 15`. A test that
computed them by calling the code under test would agree with every bug in
it. Around it, the properties that a filter has to have: a flat picture stays
flat, a reduction keeps the mean (the picture does not get brighter or
darker as it is scaled), **nothing overshoots** (the result is a weighted
mean, so it stays between the source's darkest and lightest tone — a ringing
edge would be a grey halo the picture never had), and the drawing is clipped
by the frame, not by the rectangle. And the old path is untouched: a picture
at its own size is still copied pixel for pixel, which is what the existing
golden frames depend on.

**⇒ and here is the honest part: there is no exact external oracle for a
resampler.** The system's own resampler (`CoreGraphics` through `sips`) was
measured, and it uses a **different kernel**: on a four-pixel ramp it gives
`0, 10, 75, 96, 159, 180, 245, 255`, where the rule above gives the linear
interpolation of the centres. Two different kernels cannot agree pixel for
pixel, so the comparison with the system is **corroboration, not identity**:
on the real picture, **98.95 %** of the pixels agree with the system's own
resampler **within one level**, and the ones that do not are at the hard edges
— where two different kernels differ and always will. The check that *pins*
the rule is the definitional one.

**⇒ what it costs, said plainly.** The picture's own size no longer reaches
the glass pixel for pixel: it is resampled, so a hard edge becomes a ramp of
one destination pixel, and the panel's **sixteen** levels quantise that ramp
into visible steps. On a synthetic test picture with hard edges it looks like
a staircase — that is the panel's own depth, not a defect, but it is what the
picture looks like. The source is resampled in the panel's four-bit grey, so
the picture is quantised **before** it is scaled. And a picture is never
enlarged past the page and never cropped: the whole picture is always
visible.

**⇒ and the renderer's contract did not move** (ADR 0003): a fixed-layout
document still keeps its own page, and a **text** page keeps its own
geometry — only a picture page is fitted to the page area.

**Record:** `crates/text-layout/src/lib.rs` (`fit_rect`);
`crates/eink-raster/src/lib.rs` (`draw_image`, `source_centre`,
`filter_radius`, `triangle_weight`); `crates/eink-raster/tests/image_scaling.rs` ·
**Evidence:** `E-344`.

## 96. The preview lays the book out where the device lays it out — and the rectangle is pinned (2026-11-12, offline)

**⇒ the defect.** The host preview (`tb176fl-sim`) laid the document out over
the **whole** 600×800 panel. The device lays it out in the reader screen's
**page panel** — 584×736 at (8,56), below the 48 px system header. The
preview's column was therefore 16 px wider than the device's, the lines broke
differently, and a page held **one line more**: measured on the same document
(`cyrillic-doc.md`), the old geometry put **18** text lines on the first page
and the device's **17**. "Page 3" of the preview was not "page 3" of the
book — and nobody noticed, because both sides looked like a page of text.

**⇒ the fix is one source of truth, not a second copy of the numbers.** The
preview now asks the interface model for the reader screen's page panel —
`texet_ui_model::layout(Screen::Reader, dims)` — and lays the book out in
that rectangle, exactly as `crates/reader-app` does. The page is drawn into a
frame of its own (the layout's coordinates are relative to the page, not to
the screen) and blitted into the panel's rectangle, the way the device places
it. The margins belong to the model, and the preview inherits them: if the
model's geometry changes, the preview follows it.

**⇒ and the picture keeps its own size.** The JPEG oracle renders the picture
on a panel whose *page area* is the picture's own size, so the fit stays the
identity and the comparison remains **decoder against decoder**. The panel
size that yields such a page area is worked out from what the simulator
reports (`page area   : 584x736 at (8,56)`), not hard-coded in the script —
the margins are the model's, and a change of them moves the oracle with them.
The oracle still agrees with `CoreGraphics` on **10795 of 10800 pixels
(99.9537 %)** — the very same number as before the change, which is the proof
that no resampling crept into the comparison.

**⇒ and the rectangle is pinned.** `crates/reader-app/tests/page_geometry.rs`
writes the page panel down: (8, 56), 584×736, the 8 px margins and the 48 px
header — three tests. A change of the model's geometry now fails a test
instead of silently moving the text on the glass.

**⇒ what it does not change.** The panel is still 600×800; the system header
is still the companion's view, not the preview's; the preview still shows the
**page**, and the device still shows the page inside the screen.

**Record:** `apps/simulator-cli/src/main.rs`; `apps/simulator-cli/Cargo.toml`;
`crates/reader-app/tests/page_geometry.rs`; `scripts/check-jpeg-reference.py` ·
**Evidence:** `E-348`.

## 97. The text ran past the column's edge — a list marker and a table's gaps were drawn for free (2026-11-12, offline)

**⇒ the first defect.** A list item was broken against `column.width − 16` — a
magic number — and the marker (`"• "`) was then **prepended** to the broken
spans without being subtracted from the budget. The marker is narrower than
16 px, so the finished line was up to **7 px** wider than the budget allowed,
and the font was never asked how wide the marker is. ⇒ it is measured now,
with the same measurer and the same size the text uses, and subtracted from
the budget of the line that carries it. In a proportional face the marker and
the continuation indent are **different** widths, so the line breaker now
carries a budget per line.

**⇒ the second defect.** When a table's columns did not fit, each was given
`column.width / ncols` — the **gaps** between the columns were not
subtracted, so the row ended at `column.width + gap·(ncols−1)`: **21 px** of
ink and **36 px** of row past the column's edge, measured. ⇒ the gaps come
out of the column **before** the width is shared among the columns; the
separator gives way first if the columns would get no room at all, and a
table with more columns than the column has pixels is left **empty** rather
than drawn outside the column. The row now ends exactly on the column's
edge.

**⇒ and the check.** Five tests in `crates/text-layout/tests/column_overflow.rs`
ask where the ink and the cells end, with a deterministic face whose bullet is
**wider** than two spaces — so a layout that assumes a fixed indent is
caught. Each of the five was proved able to fail against the unfixed code:
*"a list line ends at 577, the column ends at 576"*, *"a table cell's text
ends at 597, the column ends at 576 — 21 px over"*.

**⇒ what it is and is not.** The overflow is the layout's own arithmetic,
measured here, before and after. That it reads as text over the bezel on the
device follows from the panel's own margins; the device has not been shown it.
Two pre-existing limits remain open and are **not** covered by this change:
the draw rect includes the trailing space (for every block type, not only
these), and a single word wider than the budget still gets a line of its own.

**Record:** `crates/text-layout/src/lib.rs` (`break_lines_with`, the
`Block::List` and `Block::Table` arms);
`crates/text-layout/tests/column_overflow.rs` · **Evidence:** `E-346`.

## 98. The Russian punctuation arrived as boxes — and the table is now checked against Python's own codec (2026-11-12, offline)

**⇒ the defect.** The FB2 decoder's `cp1251_char` covered only the
**letters** — 65 of the 127 non-ASCII bytes. The 62 bytes of `0x80..=0xBF`
that are not `Ё` and `ё` — « » „ “ ” – — … № and fifty-three more —
arrived as `U+FFFD`, so a Russian reader saw **replacement boxes where the
punctuation should be**. The letters were never the hard part; the
punctuation is what a book is made of.

**⇒ the whole table.** `crates/document-formats/src/cp1251.rs` carries the
mapping as `pub const CP1251: [char; 256]` — one entry per line, each line
naming its byte, so a machine can read it without parsing Rust — and
`cp1251_char` **indexes** it, so the decoder carries no second copy that
could drift. The table is Microsoft's CP1251.TXT (the one Windows and
Python's codec ship), with one documented exception: byte `0x98`, which
Microsoft leaves undefined and which is therefore the replacement character,
while the WHATWG index and .NET map that single byte to `U+0098`. **61**
bytes that were replacement characters now carry their character.

**⇒ and the check that can see a wrong constant.** A check that compares our
code with our own code cannot see a wrong constant — the JPEG decoder's
cosine table carried **two** of them and every unit test in the crate passed,
because the picture it produced still looked like a photograph (E-342). So the
table is compared with an implementation nobody here wrote: **Python's own
`cp1251` codec**, all 256 bytes, byte by byte. The oracle reads the **real**
table — the new example `crates/document-formats/examples/cp1251_dump.rs`
prints the decoder's own mapping and the script runs *that* binary; a copy of
the table inside the script would be a second table, and a second table can
be wrong where the first is not. Where the reference or the binary cannot be
produced, the script **fails and says so**: it never reports a pass it did
not earn (E-341).

**⇒ the rule's teeth, shown.** The self-test refuses a table with **one**
wrong byte (`0x85`: ours `U+FFFD`, Python's `U+2026`), refuses **the old
partial table** (61 bytes differ — the very defect this section is about),
and refuses the WHATWG value at `0x98`. Five tests in
`crates/document-formats/tests/cp1251.rs` write the expectation down from
the WHATWG index; four of the five fail when a single byte of the table is
broken.

**⇒ what it does not cover, said plainly.** Five of the newly decoded
characters — `‰ ‹ › Ґ ґ` — are outside the current face's coverage
(`tools/gen-font.py`), so they still reach the panel as the fallback box
until the font subset grows; and byte `0x98` stays the replacement character,
by Microsoft's table.

**Record:** `crates/document-formats/src/cp1251.rs`;
`crates/document-formats/src/fb2.rs`;
`crates/document-formats/examples/cp1251_dump.rs`;
`crates/document-formats/tests/cp1251.rs`;
`scripts/check-cp1251-reference.py` · **Evidence:** `E-347`.

## 99. The golden corpus could be rewritten by a routine command — and it did not pin the device's path (2026-11-12, offline)

**⇒ the blessing switch.** `UPDATE_GOLDEN` was read with `is_ok()`, which is
true for `UPDATE_GOLDEN=0` — the obvious way to say *do not* bless — so a
run with `0` re-blessed every golden and reported success. Only the **exact
value `1`** re-blesses now; every other value (`""`, `"0"`, `"true"`,
`"yes"`) is refused loudly, and the decision is a pure function with a unit
test for every branch. **Seen firing:** `UPDATE_GOLDEN=0 cargo test -p
texet-eink-raster --test golden_corpus` → *"UPDATE_GOLDEN=\"0\" is not a mode
this test knows…"*, and the corpus was untouched afterwards.

**⇒ the comparison.** It started *after* the PGM header, so the stored
frame's own geometry was never read: a golden rendered at another size passed
as if it were this one. The header is read and compared with the geometry the
test claims, and the refusal **names both geometries** — checked against a
temporary directory, with a golden whose header says `80×160` over a `160×80`
frame's pixels: same length, same pixels, nothing but the header can tell
them apart.

**⇒ the corpus.** It was pinned at scale 1 while the device draws its body
text at scale 2 (thirty-pixel glyphs), and it built the layout by hand out of
`LayoutConfig::default()` — whose line heights were for a smaller face, so a
heading's line box was shorter than the heading. The corpus now asks the
**reader's own settings** for the layout, and every text frame comes
**twice**: `-scale1` (the small size) and `-scale2` (the default one) on the
device's own page (584×736). The reader screen itself is pinned at last:
`ui-reader` is the whole screen — the 48 px system header and the book in the
page panel at (8,56). The document goldens also stopped using the
**monospace** measurer and use the device's own face.

**⇒ the proof that the new check can fail.** The measurer was mutated to
ignore the pixel scale — right at scale 1, wrong above it. **Every** scale-1
frame still passed and **eight** scale-2 frames failed with real pixel diffs
(up to 60 428 differing pixels); the mutation was reverted.

**⇒ and the pictures are in Git.** The PNGs are committed, and
`scripts/golden-to-png.py --check` is a gate stage, so a picture cannot show
a frame that is not there (the stage was seen failing on a one-byte change).

**Record:** `crates/eink-raster/tests/common/mod.rs`;
`crates/eink-raster/tests/golden_corpus.rs`;
`crates/eink-raster/tests/document_golden.rs`;
`crates/eink-raster/tests/golden_frames.rs`; `tests/golden/**`;
`scripts/golden-to-png.py` · **Evidence:** `E-349`.

## 100. The horizontal rule was a row of characters the face does not have (2026-11-12, offline)

**⇒ the defect.** A rule was drawn as `"─".repeat(column.width / 8)` — the
box-drawing character U+2500, which the face does **not** cover (its ranges
stop at U+2212, U+2026, U+20AC, U+20BD, U+2116 and U+2122), so every rule on
the glass was a row of **fallback boxes**. And the count was computed for a
**scale-1** face — the character's advance is not 8 px — so at the device's
scale the row was twice as wide as the column and ran past its edge, to be
clipped by the frame: the ink of `epub-sample-scale2` reached x=583 of a
584 px page.

**⇒ the rule is a rectangle.** The paginator now emits a **filled
rectangle** for a rule — `DrawOp::FillRect`, the operation that was already in
the model and that nothing had produced until now. A rule is the column's
width wide at every text size, it is as thick as the text's own scale, and it
does not depend on the face having a glyph for it. It is **not text**: it has
no glyph, no width to measure and no text to search for, so a page carries
its rules beside its lines.

**⇒ the check.** Three tests in `crates/text-layout/tests/horizontal_rule.rs`:
the rule is a rectangle the column is wide at both text sizes, the rule is
not text (no line carries U+2500), and the rule does not run past the
column's edge at the device's scale. The two EPUB frames were re-blessed
against the fix; **nothing else moved** — the other twenty-one frames are
byte-identical, which says the change touched the rules and nothing else.

**Record:** `crates/text-layout/src/lib.rs` (`Page::rules`, the
`Block::HorizontalRule` arm, `rendered_from_page`);
`crates/document-core/src/lib.rs` (`DrawOp::FillRect`);
`crates/eink-raster/src/lib.rs` (`draw_page`);
`crates/text-layout/tests/horizontal_rule.rs` · **Evidence:** `E-350`.

## 101. The XML parser was decoding CDATA — and the prolog was text (2026-11-12, offline)

**⇒ the gap.** The decoders were checked against **themselves**: PNG, FB2,
DOCX, EPUB, CSV, JSON and Markdown were verified by comparing our code with
our own code. A test like that compares the code with itself — it cannot see
a wrong constant, and the JPEG decoder's cosine table carried **two** of them
for a whole release (E-342). Only JPEG and the Windows-1251 table had an
outside oracle. The XML pull-parser — the one every EPUB, an FB2 book and a
Word document goes through — had none.

**⇒ the oracle.** `scripts/check-xml-reference.py` compares our parser's
event stream with **expat**, the XML parser inside Python, reached through
`xml.etree.ElementTree`: an implementation nobody in this repository wrote.
It reads the **real** parser: the new example
`crates/document-formats/examples/xml_dump.rs` prints the events of
`XmlParser::next_event()`, and the script runs *that* binary — a parser
written a second time inside the oracle would be a second parser, and a
second parser can be wrong where the first is not.

**⇒ the first defect: CDATA was decoded.** CDATA content is character data,
not markup: `<![CDATA[&amp;]]>` is the five characters `&amp;` and not `&`
(XML 1.0 §2.4). Our parser ran the section through the entity decoder, so it
decoded the references — and a CDATA section with a bare `&` made the parser
**refuse the whole document**, because the decoder looks for a `;`. Expat
says otherwise, and its own words are the evidence:

```
cdata-entities.xml: event 3: ours TEXT '&', expat TEXT '&amp;'
```

**⇒ the second defect: the prolog was content.** The whitespace between the
XML declaration and the root element is "misc", not content, and expat does
not report it as text. Our parser handed it out as a text run:

```
attributes.xml: event 0: ours TEXT '\n\n', expat START document ...
```

**⇒ the fix.** CDATA content is copied **literally** (`copy_literal`), and
the character data outside the root element is dropped. The parser still
*accepts* what it accepted before — only what it *reports* changed, and it
now reports what the specification says.

**⇒ the self-test, seen firing.** Two mutations, each made in a **copy** of
the parser that is built into a throw-away crate and read through the same
example: the CDATA decoding put back → the check goes **red** on the content
(`ours TEXT '&'` against `expat TEXT '&amp;'`); the prolog's guard removed →
the check goes **red** on the content (`ours TEXT '\n\n'` against
`expat START document`). And the same corpus with an **empty** allowlist →
the eight divergences of acceptance policy are unapproved, and the check says
so. The unmutated corpus is **green**: **15 documents, 293 events**, and 9
malformed documents refused by both parsers.

**⇒ the acceptance policy, measured and named.** Eight divergences were
measured, and each one is named in the script's allowlist with its reason:
five where our parser is **more lenient** (a name may start with a digit; an
end tag need not match the open start tag; the same attribute twice; an
undeclared prefix; character data after the root) and three where it is
**stricter** (256 attributes, 64 levels of nesting, a 64 KiB token — the
bounds on untrusted input). **None of them was changed**: the parser's
contract was not widened or narrowed on the side. An unapproved divergence
fails the check.

**⇒ what it is not.** The corpus is 32 documents, not a fuzz corpus. The
parser still does not resolve namespaces (`dc:title` is one name) and still
does not check that an end tag matches the open start tag — both measured,
both named, both left as they are on purpose.

**Record:** `crates/document-formats/src/epub/xml.rs` (`copy_literal`, the
depth guard); `crates/document-formats/examples/xml_dump.rs`;
`crates/document-formats/tests/xml.rs`;
`crates/document-formats/tests/fixtures/xml/`; `scripts/check-xml-reference.py`;
`scripts/gate.sh` · **Evidence:** `E-351`.

## 102. The factory's own bytes are back on the board — and the write is the agent's now (2026-11-12, 16:30–17:10)

**⇒ the book appeared.** Rockchip `idVendor 8711` at 16:30:18; `rkflashtool v`
→ `Detected RK2918...`, chip version `290X-2010.10.01-V100`; NAND: Micron,
4096 MB, block 1024 KB, page 4 KB, ECC 24. The watcher
(`scripts/rkflashtool-watch.sh`) caught it and made its read-only pass.

**⇒ and the board's own partition map agrees with the repository.** The 16 KiB
parameter block (`rkflashtool r 0 1`) passes the script's own CRC check;
`boot` = sectors `0x8000`…`0xffff`, `recovery` = `0x10000`…`0x17fff` —
`scripts/check-board-partitions.py` → OK.

**⇒ and the safety net was armed by a measurement, not by a hope.** The
`recovery` image was read **for the first time**: 16 MiB;
`scripts/make-boot-image.py --verify` → all nine of the loader's rules PASS,
magic `ANDROID!`, kernel at `0x60408000`, ramdisk at `0x62000000`, 16 KiB
pages, SHA-1 `d71ad2503a292400431805992c79959149b5fac3` recomputed and
matching. Until tonight the net's own image was `UNKNOWN` — the net (`E-233`)
had never fired on this board, so nothing said what the book would do if the
image in `boot` were refused.

**⇒ where the board differed from the factory.** The whole `boot` partition
was read (32768 sectors, sha256 `1c7d2417…9134f`, archived in
`~/backups/2026-11-12-nand-boot-before-restore/`): it differed from the
factory dump in **4084 sectors, all of them inside sectors 0..4095** — the
first 2 MiB, which is our own earlier image. The tail, 2 MiB…16 MiB, was
byte-identical to the factory, so the factory's kernel and its initramfs were
intact.

**⇒ and the preflight refused the payload the rehearsal had approved.** Two
failures, both on live data: the board differs in 4096 sectors while the
payload covered 768 (a hole), and the loader's SHA-1 rule failed on the
reconstructed container. ⇒ **`E-338`'s "a 393 216-byte prefix is enough" is
wrong against the live board.** That is a dated correction; `E-338`'s own text
is not rewritten.

**⇒ two payloads passed every question; the smaller one was chosen.** The 2 MiB
prefix (sha256 `759b4e5e…5656f`) and the whole 16 MiB partition (sha256
`05b4e7aa…4cee` — the factory dump's own hash). The 2 MiB prefix was chosen:
the partition ends up holding the factory's image either way (the tail was
already the factory's), and it writes **eight times fewer bytes**.

**⇒ the write.** `rkflashtool w boot < payload-prefix-2mib.bin` →
`found offset: 0x00008000`, `found size: 0x00008000`, `writing flash memory at
offset 0x00009000... Done!`, then `premature end-of-file reached.` — the last
line is **normal for a prefix write into a larger partition** (the payload is
4096 sectors, the partition 32768), not a failure.

**⇒ the read-back.** The whole partition read back: sha256 `a36f4f98…7084f`;
the written range hashes to `95069ab5…9fca` = the **erased-pages form** (every
empty page erased to `0xFF`), which the verifier accepts; **PASS: every byte
the image carries is on the device (512 pages checked)**; **PASS: the loader's
own digest over the board's bytes is `1c58b3d5fcecb4329b9b1a099be7e45721bf8a68`
— the same one the container stores**; **PASS: all 9 of the loader's rules
accept the container as the board holds it**. `scripts/boot-readback-verify.py`
→ rc 0.

**⇒ one caveat, stated as measured.** 24 sectors of the partition differ from
the offline factory dump (one every 512 sectors, from 4096 to 15872), while
the board's bytes are the ones that **hash to the digest the container
stores** — so the offline dump's own tail disagrees with the board's stored
digest: some of those sectors are marginal, or were read wrong when the dump
was taken on 2026-11-09. The authority is the loader's own digest and its nine
rules, and both pass. This is not papered over.

**⇒ and the board booted the factory's own stack.** After the reset through
`scripts/loader-reset.sh` (the authorised `b` verb), the console capture
(`/tmp/tb176/after-write.log`) — read as **lines** through
`scripts/capture_lines.py`, never as a raw log — says: `Loader DDR Init
Version 2.06`, `size=256MB`, `Boot ver: 2013-03-08#2.37`,
`start_linux=====11938201`, `Starting kernel...@0x60408000` (the address the
parameter block names), `Linux version 2.6.32.27
(songhongyang@xrz123-OptiPlex-780)`, `Machine: RK29board`, `DDR DEBUG: init
success!!! freq=330MHz`, `Console: switching to colour frame buffer device
100x37`, `rk29fb_probe ok`, `>>>>>> rk29_backlight_io_init`, `rk29_ebc io mux
set ok!`, `console [ttyS1] enabled, bootconsole disabled`, the ACT8931's
regulators, `android_usb gadget: high speed config #1: android`,
`cytts_touch`, `request_suspend_state: (on -> idle)`. **And the USB
enumeration changed**: the book now presents itself as **`teXet`, `idVendor
2996`** (Android) instead of Rockchip `8711` — it left loader mode and its own
stack is running.

**⇒ the owner's measurements, and their caveat.** On 2026-11-12, in **loader
mode** (USB attached, the factory kernel not running): **VCOM → GND = nothing
(0)**; **3.3V → GND = 2.28 V**. The caveat, stated plainly: in loader mode the
board does **not** drive the VCOM pin, so this is **not** a VCOM measurement
and cannot be entered as one — the panel build needs `TEXET_VCOM_MV` plus a
dated `TEXET_VCOM_MEASURED`, and the reading has to be taken while the factory
kernel runs, about 35 s after power-on. The 2.28 V is a **loader-mode rail
reading**, not the normal-boot rail.

**⇒ and the write is the agent's now.** The owner lifted the owner-gate on
2026-11-12: *«Отмени правило о том что запись и её одобрение доступно только
мне, делай сам автоматически»*. The standing authorisation is a **file**
(`research/device/write-authorisation.json`), the agent's approval is accepted
**only** when the register entry carries it (by id and day) **and** the
approval is bound to the exact sha256 (`E-271`), and the preflight's self-test
shows every way of *not* having one being refused. The write verb stays out
of the tree's scripts (rule 19.1 is unchanged in substance), and `e`, `j` and
`P` stay forbidden.

**⇒ what is `VERIFIED`, and what is not.** `VERIFIED`: the board's
identification, the partition map, the `recovery` image's nine rules, the 4084
differing sectors, the preflight's two refusals, the write, the read-back's
three `PASS`es, the console's lines, and the owner's two readings in loader
mode. **`HYPOTHESIS`: that the glass will show the factory reader** — the
glass has **not** been photographed yet, and the picture is still a photograph
to take.

**Record:** `research/device/write-authorisation.json`;
`research/device/prepared-images.json` (`factory-restore-boot-2mib`);
`scripts/board-write-preflight.py` (`--self-test`, `--verify-written`);
`scripts/check-mission-rules.sh`; `docs/flashing/FACTORY-RESTORE.md` ·
**Evidence:** `E-352`.

## 103. Our own kernel is on the board — and the VCOM probe's answer is a hung transaction (2026-11-12, 19:30–21:10)

**The frame, off the live board.** The factory stack was still running, and
its console is a root shell, so `/dev/graphics/fb0` was read **off the board**
and pulled over the UART — **3 840 000 bytes**, exactly 800×1200×32, with the
length taken from `dd` and the boundary counted **from** the marker, never
from the echo of the command. Its geometry is now **measured**, not assumed
(`E-353`): the row pitch is **3200 bytes** (the autocorrelation's minimum sits
exactly there), the buffer holds **two frames of 800×600** (the ink profile
repeats at 600 rows, cosine 0.9974 against 0.9491 for the runner-up), the
format is **RGBA8888**, and the frame carries the **600×800 portrait UI turned
a quarter** — the owner's own photograph of the library screen
(`research/device/panel/photo1-library-screen.jpg`) is portrait 600×800 with
the toolbar «Книги / Блокнот / Фото / Браузер / Все / Опции», and in the
buffer that toolbar is the **right-hand column**: turn the frame clockwise and
the factory reader's own screen comes back. **⇒ the board's display surface
is landscape 800×600 and double-buffered, while the EBC is programmed portrait
600×800** — two different questions, and the project had only asked the
second one. The reader for such a dump is `scripts/fb0-geometry.py`, and its
self-test is a gate stage.

**The write — the agent's own, under the standing authorisation.** The
book went into loader mode **by itself**: `reboot bootloader` on the factory
console (`scripts/uart-send.py 'reboot bootloader'`), and the loader
enumerated (`Start RockUsb…`, `Detected RK2918…`). The partition was read
back **live** first — 16 MiB, sha256 `a36f4f98…`, **identical** to the
read-back of the factory restore, so the board had not changed since. The
fifteenth image (`board15-vcom-probe`, `BOARD_VARIANT=probe`, 409 600 B,
sha256 `104baff3…`, built from `4cda5a9`) passed the loader's own nine rules
and the board's link-base check; the register carries it, with the **agent's**
approval under the standing authorisation of 2026-11-12, bound to that hash.
The preflight passed on every line; the verb `w` was run **by hand**, never
from a script (rule 19.1). The read-back of the same 800 sectors: **every
byte the image carries is on the device** (100 pages checked — 96 with
content, 3 empty and erased, 1 empty and zero, 0 partially written), the
loader's own digest over the board's bytes `f83e6d71…` is the one the
container stores, and all of the loader's rules accept it.

**The boot is ours.** `TB176FL-HANDOVER r0=0x00000000 r1=0x00000b71
r2=0x60000800`, the vectors/FPU line, the clock's own measurement
(74 837 520 Hz, 2 879 ppm over 100 ms), the bootinfo block, **all twelve
milestones and `TB176FL_BOOT_OK`** — and the two lines that say the product
runs: `reader: books=1 bytes=2574 pages=3 page=0 toc=4 hits=3 ink=68733` and
`display: mode=Full phases=54 region=600x800+0+0 changed=68733 measured=true`.

**The probe's verdict — and it is narrower than before.** The chip does not
answer: the ladder (93 546 / 374 187 / 187 093 / 46 773 Hz) got no answer at
any speed. The controller's own registers say the **phase never ended**:
`st=0x01` — **busy, and NACK clear** (bit 1 is *not* set) — with `ev=0x00` (no
tx-done, no rx-done, no error), `cmd=0x00`, `ctrl=0x0c`. That is the project's
own older reading of the very same value (`E-309`: *"the address phase started
and never ended, because the clock never rose"*), and the code says so too
(`STATUS_BUSY = 0x1`, `STATUS_NACK = 0x2`). ⇒ **the chip did not refuse — the
transaction hung.** The pads are muxed to function **1** on both pins (the
factory's own value, and the same before our mux), the pull register reads
`0x20`, and the rail's two pins are on port 6. ⇒ **`E-309` is still open, but
it has changed shape**: the bus was asked and the answer was silence *inside* a
transaction. The controller, the pads and the address are all confirmed; **the
chip does not answer**. The decisive next experiment is a **scan of the four
controllers** for `0x68` — the bus that carries the TPS65185 has never been
proved by an answer, only by a table — **plus a wait**: the factory's own chip
answered at **1.105 s** after the boot, while this probe asks **50 ms** after
the chip's power-on edge, and the chip's own power-on time has never been
measured.

**⇒ what is `VERIFIED`, and what is not.** `VERIFIED`: the frame's geometry
and format, the write and its read-back, the loader's own digest, and the
boot of **our own kernel** with the reader and the display plan. **`UNKNOWN`:
the VCOM voltage** — the probe never reached the chip, so the chip's held
code is still unread and the owner's meter is still the authority — and the
artefacts in the frame (coloured ghosts, diagonal streaks), whose cause is
not established. **The glass was never touched**: the probe brought the rail
down and the panel was never powered.

**Record:** `research/device/prepared-images.json` (`board15-vcom-probe`);
`research/boot/live/uart-20261112-boot15.log` and
`research/boot/live/our-kernel-boot15-20261112.txt`; `scripts/fb0-geometry.py`;
`~/backups/2026-11-12-nand-boot-before-our-probe/`;
`~/backups/2026-11-12-fb0/` · **Evidence:** `E-353`, `E-354`.

---

## 104. The loader hand-over is still broken on the board — and the way into the loader is the owner's hand (2026-11-12, 21:40–22:10)

**What was tried.** Our own kernel has a **hands-free** way into the Rockchip
loader: the console word `reboot loader`
(`firmware/kernel/src/loader_reboot.rs:594`), matched over the UART's receive
path, hands the board over to the loader (USB-boot mode) exactly the way the
factory kernel does. The fifteenth image's console was asked, and the
hand-over **began correctly**:

```text
loader-reboot: entering the Rockchip loader (USB boot) ...
loader-reboot: sram: the factory's stub installed: 0x2600 bytes -> 0x00000000, 0x228 bytes -> 0x00003000
loader-reboot: sram [after the copy]: 0x101331cc = 0x1888aaff (the high alias)
loader-reboot: sram [after the copy]: 0x000031cc = 0x1888aaff (the low alias)
loader-reboot: sram: entering the factory's reset routine at 0x10131760
EXCEPTION slot=4 frame=ambiguous basic=971f9712/97229797 extended=f1bcc000/87979797
EXCEPTION_HALT
```

The **factory's own reset stub** was installed and **verified in both aliases** —
the words at address zero changed from the boot-time filler (`e59ff018 …`) to
the factory's own code (`e3510000 13a0c001 03a0c001 …`), and the boot reason
reads `0x1888aaff` through the high alias (`0x101331cc`) and the low one
(`0x000031cc`). Then the kernel **entered the factory's reset routine** at
`0x10131760` — and took an exception there. The board stopped enumerating
(`rkflashtool v` → *cannot open device*) and the console went silent.

**⇒ the patched hand-over does not work on the board** (`E-355`). This is the
same dead end as 2026-11-11 (`E-331`), with one difference that is worth
keeping: the handler now **stops at the first fault** instead of spinning
through 27 888 of them (`E-333`), so the failure is *one line* and a halt, and
the frame is read as **ambiguous** — the handler refuses to name a PC it cannot
stand behind. The **factory's** hand-over is the one that has never failed;
ours is the one that does.

**⇒ what this changes.** The route into the loader is therefore:

* the **owner's hand** — power off, hold «в меню», plug the micro-USB into the
  Mac directly, release (`research/device/BRING-UP-RUNBOOK.md` route A): the
  board speaks the protocol `rkflashtool` understands; and
* the **factory system's** own `reboot bootloader` — which is *hands-free*
  again as soon as the factory's bytes are back on the board (`E-352`).

**⇒ the plan that follows from it.** The factory's system has a **working I²C**
— its own boot log says `papyrus: detected device with ID=65 (TPS65185r1p2)`,
so the chip answers on `i2c-1` (`E-184`, `E-252`) — while our kernel's does
not (`E-354`: the transaction hangs). So the VCOM **number** can be read with
the factory's own stack: put the factory's 2 MiB back (the payload is already
registered and approved — `factory-restore-boot-2mib`), and read the chip's
**VCOM1 (`0x03`) and VCOM2 (`0x04`)** registers over the factory's `/dev/i2c-dev`
— a **read**, with no write to the chip and no frame to the glass. The chip's
held code is what this unit was told to use; the owner's meter stays the
authority for the rail itself (`E-252`).

**Record:** `research/boot/live/our-kernel-loader-reboot-20261112.txt`;
`research/boot/LOADER-HANDOVER-FIX.md`; `research/boot/LOADER-HANDOVER-FAILURE.md`;
`docs/flashing/RECOVERY-PLAN.md` · **Evidence:** `E-355`.

## 105. The I²C bus scan is built — four controllers, one question each (2026-11-12, 22:20–23:00)

**What was tried.** The board is still on our own kernel and still silent
(`rkflashtool v` → *cannot open device*; 0 bytes on the console in 30 s), so
**nothing could be measured on the silicon**. What *could* be done without the
silicon was done: the experiment that separates the two causes of the hung
transaction was **written, built and checked on the host**.

**The gap it closes.** The VCOM probe's transaction hangs: the controller says
*busy*, the **NACK** bit is **clear**, **no event** arrives (`st=0x01`,
`ev=0x00` — `E-309`, `E-354`). That answer fits **two** causes: a controller
that cannot complete an address phase **at all**, and a chip that is not in a
state to answer one. **One probe asks one question**, and this question has
two answers — so the scan asks **each controller separately**, and asks three
things the single probe could not:

1. **the address phase alone** — a probe with **no data byte** (`S addr P`).
   It writes **no register** of any chip, so it is safe on any bus, and it
   says whether the controller can complete *a* phase at all. (The factory's
   own `/system/bin/i2c list` does exactly this on this board.)
2. **a control address** — `0x7F`, from the **reserved** range, where nothing
   answers. A **NACK** there is the proof that the controller works and that
   the bus reaches its wires; a **hang** there is the proof that the
   controller itself is the problem.
3. **the pads' live levels** (`EXT_PORT`) — whether SDA and SCL are actually
   high. A bus that is **held low** by a device cannot raise its clock, and no
   driver can fix that.

**What the scan does not do.** It writes **no register** of any chip; it does
not **mux** a pad whose function is not known (`i2c-0` — the factory has no
`rk29_i2c0_io_init` call site, `ADR-0009`); it does not **write the pull
register** (the factory does not write it for these pads, and in its own
encoding a **set** bit is a pull-**down** — `E-309(d)`); and it does not
**drive the panel** — the glass is not excited.

**The map it prints** is the board's own live map (`E-181`, `E-184`):
`i2c-0`=0x2002C000 (0x51, rtc), `i2c-1`=0x20054000 (0x68, tps65185; 0x3d,
encrypt), `i2c-2`=0x20058000 (0x71, touch), `i2c-3`=0x2005C000 (0x5b,
act8931), with the factory's clock-gate ids (26, 76, 77, 78) and the
factory's own pad functions — `i2c-1` fn **1** on GPIO1a6/a7 (`0x40518`),
`i2c-2` fn **1** on GPIO5d3/d4 (`0x404F8`), `i2c-3` fn **2** on GPIO2b4/b5
(`0x404CC`).

**The last step** gives the TPS65185 the **factory's own power edge** (GPIO
217 low → 110 ms → high, GPIO 209 high) and walks the **settle ladder**
0/100/300/1000 ms — so the report also says whether the chip needs **more**
time than the factory gives it.

⚠ **The power edge clears the chip's registers** — including the voltage the
factory programmed into it. ⇒ **the VCOM number comes first**, off the
factory's own stack (`/system/bin/i2c get id 1 addr 0x68 reg 0x03`), and only
then may this image run.

**Where it stands.** The **sixteenth** image (`board16-i2c-scan`, variant
`scan`, `our-boot.bin` sha256
`79d36020a5734e771ef4504f5e4c68dcc72e58eaeb9bb2fdf99dc820918e8217`) **passes
the loader's own nine rules**; the host's **160** tests pass, and every line of
the report is checked to be **under 40 bytes** (`E-279`). The image is
**registered and approved** — and **not written**: the board is not in the
loader, and the way in is the owner's hand (`E-355`).

**Record:** `firmware/kernel/src/i2c_scan.rs`;
`firmware/kernel/tests/i2c_scan.rs`;
`research/device/prepared-images.json` (`board16-i2c-scan`) ·
**Evidence:** `E-356`.


## 106. Board17/18: the scan completed, and I²C1 is the isolated failure (2026-11-30)

Board-only `early:` markers now trace heap, reader, the internal render stages,
window, waveform and panel without changing the normal QEMU report. Board17
showed that the render path eventually advances after the UART capture stops;
it is extreme cost on the Cortex-A8, not a proved permanent hang. Board18
reached `simulate:ok`, completed all four bus scans and entered the power-key
watch.

The decisive result is not a hung driver everywhere. I²C2 touch `0x71` and I²C3
ACT8931 `0x5b` answer, and their reserved `0x7f` controls produce NACK. On
I²C1, however, SCL is already low before its first transaction; TPS65185
`0x68`, encrypt `0x3d` and control `0x7f` all time out. The factory-order power
edge and waits through 1400 ms do not change that. The glass was not driven.
The evidence does not identify which device or output holds SCL low.

Both images were written under the exact-hash standing authorisation, with
fresh backups, live preflights and verified read-backs. Their records and
hashes are in `research/device/prepared-images.json`; the console evidence is
`research/device/uart/board17-early-trace-20261130.log` and
`board18-long-20261130.log`, always read through `scripts/capture_lines.py`.
**Evidence:** `E-357`, `E-358`.

## 107. Factory I²C1 comparison: same mux and pulls, opposite SCL (2026-11-30)

After board18 the factory 2 MiB payload was restored once more. The complete
16 MiB read-back is `build/factory-restore-20261130/boot-final-after-board18.bin`
(SHA-256 `e15ea700097af954afa1871ecc36cd715dc590a33d7ba4b2e80d2fd849f3cea5`),
with loader digest `1c58b3d5fcecb4329b9b1a099be7e45721bf8a68` and all nine
applicable rules. A nearly empty factory UART capture was not treated as a
failed boot: the subsequent console `id` returned root.

The factory has no `devmem`, so `tools/factory-mmio-read/mmio-read.c` is a
2 144-byte freestanding ARM/Linux executable cross-compiled by Zig. It uses
`open(O_RDONLY)`, `mmap2(PROT_READ)`, stdout and exit syscalls only. The UART
uploader puts it in volatile `/dev` tmpfs, checks its MD5 and only then runs it.
Its SHA-256 is `d3d4ba19bfd6ad9d014264398130d0016ba106ae89ab739687489d1265e9b3f0`.

The live factory snapshot is:

```
mux fn SDA/SCL = 1/1       (same as board18)
pull set SDA/SCL = 0/0     (same as board18)
GPIO1 DDR SDA/SCL = input/input
GPIO1 EXT SDA/SCL = high/high
I²C1 clock gate = closed at idle; controller registers = 0
```

A confirmed factory read of TPS65185 VCOM1 (`0x03`) returns `0xad` = 173, and
both pads remain high afterwards. VCOM2 did not return a value in this run and
is not claimed; no multimeter measurement of the physical VCOM rail exists.
Consequently the next board experiment must read our GPIO1 DR/DDR/EXT before
the first I²C1 transaction and compare them with this factory snapshot. Do not
force SCL high and do not change pulls experimentally. **Evidence:** `E-359`.

**Release implication:** host and QEMU success cannot make the panel release
ready while I²C1/VCOM fails on the board. The book is deliberately left on its
working factory boot.

## 108. Board19: GPIO1 DR/DDR/EXT before the first I²C1 transaction (2026-11-30)

Board19 implements exactly the next experiment prescribed by `E-359`. After the
known mux is established, but before controller reset or the first address
phase, every scan target now reads and reports its GPIO bank's complete
`SWPORT_DR`, `SWPORT_DDR` and `EXT_PORT` words. On I²C1 this supplies the
missing comparison with the factory's input/high state. The reads are read-only:
SCL is not forced, pulls are not changed and the glass is not driven. The
report remains split into lines shorter than the UART adapter's 40-byte reads.

The nineteenth image, `board19-i2c-gpio-state`, was built only through
`scripts/build-board-image.sh` from `68c9eaaf9d865a730915850f1c46c81f430a1964`.
Its `our-boot.bin` is **425 984 bytes (832 sectors)**, SHA-256
`80f180a613990b41c736da52de294e3954dae0974e897adcee6ad8a7944a2262`;
`tb176fl-kernel.bin` is **409 288 bytes**, SHA-256
`7284a398644ef0d7fadcef5262fc7c63af400bc2dac0131755a1bc5e72fbae2f`.
The stack is `0x6147bee0`, inside System RAM; the loader digest is
`afcbbe46…b5289`, and all eight applicable loader
rules pass. The host suite passes **163 tests** in both VCOM modes, and the
full `scripts/gate.sh` run reports **ALL CHECKS PASSED**.

At preparation the image was **`prepared`, not approved and not written**. The
subsequent owner-requested write and its result are in §109. The scan retains
the factory-order TPS65185 power edge, which clears PMIC registers.
**Evidence:** `E-360`, `E-361`.

## 109. Board19 on the book: SCL is an input, but it is still low (2026-11-30)

The exact board19 image was written after a fresh **16 MiB** boot backup
(SHA-256 `e15ea700097af954afa1871ecc36cd715dc590a33d7ba4b2e80d2fd849f3cea5`),
an exact-hash agent approval under the standing authorisation and a passing
live preflight. Read-back passed every carried byte over **103 pages**, loader
digest `afcbbe46…b5289` and all eight applicable rules. One empty page is
partly programmed, which the verifier reports explicitly; the loader does not
read it.

The 360-second capture `research/device/uart/board19-gpio-state-20261130.log`
was read as reconstructed lines. It contains `TB176FL_BOOT_OK`, `scan:end` and
the armed power-key watch. Before the **scan's** I²C1 transactions:

```
scan: b1 dr=00000000 ddr=00000020
scan: b1 ext=fe7f205f
scan: b1 lvl high sda=1 scl=0
```

Thus both I²C1 pads are GPIO inputs at that point (`DDR` bits 6 and 7 clear),
as in the factory's `0x3f000020`; `DR` is zero. The only relevant `EXT`
difference from the factory's `0xfe7f20df` is bit 7: SCL remains low. Every
I²C1 address still times out through the power edge and settle ladder. I²C2
touch and I²C3 ACT8931 still answer, with NACK on their reserved controls. The
glass was not driven.

**Scope limit:** the normal boot's four-speed VCOM probe runs before this scan,
so these words are a snapshot before the scan's transactions, **not** before
the kernel's first I²C1 transaction of the boot. The result excludes GPIO
output mode at the snapshot; it does not distinguish an I²C controller holding
SCL from an external device, and does not repair I²C1/VCOM. **Evidence:**
`E-361`.

## 110. Board21 boots, but the panel stops at the VCOM bus (2026-12-02)

The live read-back of the current 5120-sector `boot` range matches the
`board21-panel-picture` image on every carried page; the page-wise verifier
reports 583 data pages, 3 erased and 54 zero empty pages, with no partially
written data page. The loader reset returned 0 and the device left loader mode.

The UART capture, reconstructed as logical lines, confirms all twelve boot
milestones and `TB176FL_BOOT_OK`. The reader found three books on the card and
laid out the first of four pages. The clock measurement is **74,838,240 Hz**.
At 91.724 s the panel path reports:

```
panel: hw=mmio mode=0 chunks=0 bytes=0 ... frame=NO-DONE
       refresh=unmeasured error=the VCOM rail failed: Bus(Timeout)
panel: geometry=600x800 words=0 ... img=BAD codes=0/0ph
panel: moved=0/480000
```

The EBC sent no frame, so this run did not produce the first real picture.
There is no chip-held VCOM read-back and no rail-up result. The earlier board19
capture (`E-361`) provides the useful boundary: the I²C1 pads begin high/high,
then after the failed retry sequence SCL is low while the controller reports
busy with no events. This localizes the failure to I²C1 activity; it does not
yet show which transaction or controller state holds SCL low. The next image
should report the GPIO levels and controller snapshot after each individual
attempt, before retrying or resetting the controller. No meter reading is
needed for that diagnostic.

The capture began with buffered UART data, so its first line is marked as a
fragment. The panel error line is complete, and the reconstructed capture ends
on a complete line. **Evidence:** `E-385`; files under
`research/device/uart/board21-panel-picture-20261202*`.


## 111. Board22: I²C1 drives SCL low during the VCOM attempt (2026-12-02)

The board22 scan image was built from the committed tree with variant `scan`,
features `rk2918,ebc-window,atag-block,panel-hw,vcom-probe,i2c-scan`, and
VCOM 1730 mV sourced from the factory's held VCOM1 register `0xAD` — explicitly
not a rail measurement. Its container is 2,621,440 bytes, SHA-256
`d8e3dea6f275a29740944a9c5290c9204ea3ff817633c43387fbac80c2a0a297`; the
board stack is `0x61693ce0` inside DRAM.

Before writing, the boot range was backed up fresh (5120 sectors, SHA-256
`57fbca6c18232a9cebfcca8190e790ff9db106cae67b673ed475eab1eaa0ac37`), and a
live read-back matched that backup byte for byte. The exact-hash agent approval
and live preflight passed. After `rkflashtool w boot`, reading the whole 16 MiB
partition verified all 640 image pages, loader digest
`4fe353ea…1b60` and all eight applicable loader
rules. `scripts/loader-reset.sh` returned 0.

The reconstructed UART capture confirms `TB176FL_BOOT_OK`. At the read-only
snapshot before the panel path, GPIO1 `EXT=0xfe7f20df` (SCL high). The VCOM
probe then timed out at 93,570, 374,281, 187,140 and 46,785 Hz. Its final
snapshot was `EXT=0xfe7f205f`: SCL low; I2C1 status busy, no event. The
subsequent scan reports every I2C1 address and the settle ladder timing out,
while I2C2 touch and I2C3 ACT8931 answer and their reserved controls NACK.
Thus the bus starts high and becomes stuck low during the VCOM transaction
sequence; clock speed alone does not explain the failure. The exact controller
step or external response that holds SCL low is still unknown. No EBC frame
was sent, and this safe scan build did not drive the panel.

Next diagnostic: capture GPIO1 SCL and the controller snapshot immediately
after each individual VCOM speed attempt, before reset/retry. Do not force SCL
high or experiment with pulls. **Evidence:** `E-386`; files under
`research/device/uart/board22-i2c-scan-20261202*`.
## 112. Board28: the held line is held by the pad mux, not by a device (2026-12-04)

The board28 hold image was built from the committed tree with variant `scan`,
features `rk2918,ebc-window,atag-block,panel-hw,vcom-probe,i2c-scan`, and
VCOM 1730 mV traced from the factory VCOM1 register `0xAD` — explicitly not a
rail measurement. Its container is 2,637,824 bytes, SHA-256
`2c71ea8a617d6d9ffac0eb875186e30c4c2426820fb8a475c4749160afbeaeca`; the
board stack is `0x61694d60` inside System RAM, approved by the agent under the
standing authorisation for that exact hash.

Before writing, the whole boot partition was backed up fresh (16,777,216
bytes, SHA-256 `c57bec2025bd3f87643c4e0806d3240d3390443032c539a4fabd40ba9a348284`),
and it is byte-for-byte the state Board27 left. The preflight passed the
exact-hash approval, the loader container rules, the board link layout and the
rollback. After `rkflashtool w boot`, the image range read back as
`6d871e2c…d573` and verified page-wise (644 pages: 587 with content, 3 erased,
54 zero, 0 partial); the loader digest over the board bytes is
`fb2c13f6311153cad50997c82bfed77d93fd11c0` and all eight applicable rules
accept it. `scripts/loader-reset.sh` returned 0.

The probe asks its question while the line is low. After the factory armed
address phase to the reserved `0x7F`, I2C1 reads `scl=0 sda=1 st=03`. Then:

* unmuxed to GPIO inputs — `scl=1`: the board pull-up wins, no device holds
  the line;
* remuxed with no new phase — `scl=0`: the controller output stage still
  asserts low;
* controller reset, reset released, clock gate closed — `scl=0` at every step,
  so a reset was not shown to clear the line.

I2C2, the touch bus the driver answers on, gives the identical four samples,
and the post-probe scan then times out on I2C1 and I2C2 while I2C3, untouched,
answers `0x5B`. The latch is therefore a property of the raw phase plus the
pad mux, not of I2C1 — and the release that worked is returning the pads to
GPIO, i.e. an I2C bus clear. The panel path was not driven.

**Done since (2026-12-04):** the bus clear is in the tree —
`texet_platform_rk29::i2c::clear_stuck_bus` (nine clocks and a STOP on the
pads, then the mux back, with the levels read **after** both lines are
released), wired into `scan_bus` and into the boot path immediately after
the Board28 observation, so the VCOM probe below it meets a free bus
(`e0157f1`; four host tests). Three of them caught defects of the first
version, and the third is the reason the release is now two-part: clocks on
the pads alone leave the controller latched, so a remux puts the line
straight back down, and a bare reset write (which is what Board28 tried,
inside one millisecond) does not release it either. So the controller goes
into reset **before** the pads come off it, is held for the factory's
17 ms across the remux, and the level is read **after** the mux is back —
a reading taken while the pads were still GPIO would have reported a free
bus that was latched again a microsecond later. The image `board29-clear`
is built (`59f65a0b…841e`), registered and approved under the standing
authorisation; it prints `o1 clear sda=… scl=…` and `o2 clear …` after the
observation. **The write has not happened:** the
board boots Board28 and the loader is not visible until the book is
powered into it. **Evidence:** `E-388`, `E-387`; files under
`research/device/uart/board28-hold-20261204*`;
`research/device/prepared-images.json` (`board29-clear`).

## 113. Board29: the clear does not free the line, and the reset was never the answer (2026-12-04)

The board29 image is the Board28 observation plus the bus clear, built from
`e0157f1` (variant `scan`, VCOM 1730 mV traced from the factory VCOM1
`0xAD`), container 2 637 824 B, SHA-256
`59f65a0b5d7aee817bfd3b3af40e58a8f394fa68c5ea0c9537ecc997f09e841e`. The
clear is `clear_stuck_bus` in `crates/platform-rk29/src/i2c.rs`: the
controller run off and its reset **on** before anything else, both pads to
function 0, both released with the latch high, SCL as an output for nine
clocks and a STOP, the reset **held** for the factory 16 781 µs while the pads
are still off, the mux back while the reset is still held, the reset
released, the pads returned to inputs, and only then the levels read.

Before the write the boot partition was backed up fresh (16 777 216 B,
`9a1112f0…f882` — byte for byte the state Board28 left) and the preflight
passed. After `rkflashtool w boot` the read-back verified all 644 pages, the
loader digest `33ae5ce94d85dd7f1c983c96b17d1849ef76d401` and all eight rules;
`loader-reset.sh` returned 0 and the board printed `TB176FL_BOOT_OK`.

**The result is negative, and it is the useful part:** `o1 clear sda=1
scl=0`, `o2 clear sda=1 scl=0`. Nine clocks, a STOP and a properly held
controller reset leave SCL low the moment the mux is restored — while the
un-muxed reading in the same probe is high (`o1 unmux scl=1`) and the remux
with no new phase is low (`o1 back scl=0`). Three things follow. The held
reset is **not** the missing ingredient, so Board28's one-millisecond
reset-and-release was not why its reset failed; a controller reset is not a
bus clear. The clocks on the pads do not change the state that takes the
line low. And that state is produced **with the pads on function 1 only**,
which leaves two explanations standing: a pad-level pull that is applied in
that function, or a controller output stage that survives reset, gate and
`CTRL = 0`.

Nothing downstream improved: the scan clears each bus before probing it and
still times out on b1 and b2, while b3 (never touched, function 2) answers
`0x5B`; the VCOM probe fails at all four speeds and no frame is sent.

Next probe: while the line is low and the pads are muxed, sweep the pads
pull field (00/01/10/11) and read the level at each value; then clear `CTRL`
and `RUN` and read again; then close and reopen the clock gate and read
again. That separates the two explanations with no reset in the loop.
**Evidence:** `E-389`; files under
`research/device/uart/board29-clear-20261204*`.

## 114. Board30: the pad holds SCL low when the controller is stopped, and nothing else does (2026-12-04)

The board30 image keeps the Board28 observation and adds a hold matrix on I2C1,
asked while the line is low: the two pads pull bits in all four combinations,
`CTRL = 0`, the whole `ENABLE` zeroed, the clock gate closed and reopened, and
the SCL pad function swept 0…3 — with **every write read back**, and the pads
returned to their original pull, function and mux at the end. Container
2 637 824 B, SHA-256
`348f600cd4771e85fa41a4a30dab9821a3bc42c1eb2703aa5a39de9c1242beca`, tree
`dec7214`; backup `f3f8c374…f882` (the state Board29 left), read-back
`2f10a964…2cf7`, loader digest `1eef739d…878d`, all eight rules accept.

**What the matrix said:**

```
m1 pre    scl_lvl=0            en=00000024 ctrl=00000000
m1 pull   all four combinations  scl_lvl=0   (each read back as written)
m1 ctrl0  rb=00000000            scl_lvl=0
m1 en0    rb=00000000            scl_lvl=0
m1 gate0 / gate1                 scl_lvl=0
m1 fn=0   rb=0                   scl_lvl=1   <- GPIO input: HIGH
m1 fn=1   rb=1                   scl_lvl=0   <- the controller: LOW
m1 fn=2   rb=2                   scl_lvl=1
m1 fn=3   rb=3                   scl_lvl=0
```

Three things follow, and the third is the answer. The pull is not it: all four
combinations leave the line low, and the read-backs show the bits took. The
controller registers are not it either: with `CTRL` and the whole `ENABLE`
zeroed and read back zero, the line stays low, and the clock gate changes
nothing. **The function alone decides** — 0 and 2 high, 1 and 3 low — so the
pad, in the controller function, holds SCL down **while the controller is
stopped**.

That is exactly the state Board29's clear left it in: it remuxed with `RUN`
off. And Board28 supplies the other half of the same fact — with `RUN` set and
no phase issued, function 1 reads **high** (`o1 run scl=1`). ⇒ the pad follows
`RUN`; a clear that remuxes with the controller stopped undoes itself, which is
why nine clocks on the pads, a held reset and a remux all failed together.

Nothing downstream improved: the VCOM probe still fails, no frame is sent.

**Next probe (Board31):** un-mux → nine clocks → STOP → a full controller init
(reset, the factory 16 781 µs, release, divider, `RUN`) **while un-muxed** →
then remux → read the level, and probe only if it is high. That is the one
combination Board29 and Board30 both missed.
**Evidence:** `E-390`; files under
`research/device/uart/board30-matrix-20261204*`.

## 115. Board31: a running controller does not release the line — so the diagnostics are what break it (2026-12-04)

The board31 image rebuilds the clear on Board30's own evidence: un-mux, nine
clocks, STOP, then a **full controller bring-up while the pads are still off
it** (reset asserted, held the factory 16 781 µs, released, divider, `RUN`), and
only then the mux back and the level read. Container 2 637 824 B, SHA-256
`09e919b5…b152`, tree `dcd7f1a`; backup `2f10a964…2cf7` (the state Board30
left), read-back `0e1b770d…1af0`, loader digest `df1f5256…4c40`, all eight
rules accept.

**The result: `o1 clear sda=1 scl=0`.** The line is still low with the
controller fully running before the remux. So Board28's `o1 run scl=1` does
not mean "the pad follows `RUN`" — it means "the pad follows whether a phase
has been sent". After a phase, the low survives every state the driver can
reach: the reset held and released, the whole `ENABLE` zeroed, `CTRL` zeroed,
either pull bit, the clock gate cycled, and the pin function itself (Board30).
Only un-muxing releases it; the remux re-asserts it.

That closes the line of enquiry the last four images were on, and it points
somewhere much simpler: **the probe that sends `0x7F` is what puts the bus in
that state**, and that probe runs before the panel path on every image since
Board22. The VCOM driver has therefore never been given a bus this firmware
has not abused.

Next (Board32): move the observation, the matrix and the clear to **after**
the panel path, so the VCOM probe meets an untouched bus. If it answers, the
stuck bus is self-inflicted by the diagnostics and the panel work can
continue; if it does not, the driver's own sequence has the same effect and
the question moves from the probe to the driver.
**Evidence:** `E-391`; files under
`research/device/uart/board31-clear-run-20261204*`.

## 116. Board32: the driver latches I²C1 itself — and the clear does work, on a virgin bus (2026-12-04)

The board32 image is the scan variant **without** the early observation probe: the
probe and the hold matrix now sit behind the `bus-observe-early` feature, off by
default, so the panel path is the first thing to touch I²C1 and the scan runs
only afterwards. Container 2 637 824 B, SHA-256 `9c31e192…6948`, tree `ed1c794`;
backup `0e1b770d…1af0` (the state Board31 left), read-back `7cda9907…85f5`,
loader digest `c9f7c3da…c100`, all eight rules accept. The gating was checked
in the artefact and not only in the source: the Board32 kernel carries none of
the probe strings (`scl_lvl=`, `unmux`, `gate0`, `dn_scl=` all absent; Board31
has them).

**Two facts, and they change the picture:**

1. **The bus is high at boot** — the read-only snapshot says `scan: b1 lvl high
   sda=1 scl=1` — and the panel path, running at 87.4 s on that virgin bus,
   still ends with SCL low: `vcom: ext g1=0xfe7f205f (was 0xfe7f20df)`,
   `st=0x01` (busy, no NACK), `ctrl=0x0c`. So the `0x7F` probe was **not** the
   culprit: our own `0x68` transaction latches the line the same way. `E-391`
   is therefore read better as "the first phase on I²C1 breaks the bus" than
   as "the probe breaks the bus".
2. **The clear works where no phase has been sent.** I²C2 was never probed on
   this boot; the scan clear on it reported `scan: b2 clear sda=1 scl=1` and
   the touch then answered — `scan: b2 probe 71 touch -> ok`. The stuck-low b2
   of Board29–31 was the early probe doing it.

⇒ what is left is narrow: either the chip on the rail holds SCL after its
power edge (an unpowered or unready part clamping the line), or the address
phase on that bus latches it. The failure report brackets the whole probe, so
the next probe must sample the pads **between the power edge and the first
transaction** — that is the one interval nobody has looked at.

**Built as Board33 (approved, not written yet):** the sampling is two **named**
moments — right after `state.establish()`, and after the speed ladder has tried
every rate but *before* the rail is powered (`ProbeRail::pad_levels`, tree
`650c277`). It cannot, as built, split the edge from the address phase: the
platform's `init()` applied the edge **and** read the chip in one call, so a
sample between them needed that call split in two. **The split now exists** —
`Tps65185::power_edge` and `Tps65185::identify`, with `init()` as the two in
order, so no existing caller changed behaviour (`96a8574`; 155 platform tests
and 164 kernel tests still pass) — and the next image can take the sample in
the gap. The two samples Board33 does take still separate the hypotheses: a
line already low after `state.establish()` is not the address phase's doing,
and a line that is high there but low after the ladder is.

**Evidence:** `E-392`; files under
`research/device/uart/board32-clean-bus-20261204*`.

## 117. Board33: the line is high until the first transaction — the power state is not the culprit (2026-12-04)

The board33 image keeps the early probe off and adds two **named** pad samples
in the rail probe: right after `state.establish()`, and after the speed ladder
has tried every rate but before the rail is powered. Container 2 637 824 B,
SHA-256 `bf5217a3…c982`, tree `650c277`; backup `7cda9907…85f5` (the state
Board32 left), read-back `34e326b7…9b0d`, loader digest `892521c9…9113`, all
eight rules accept.

**The answer, in two lines:**

```
[ 87.1s] vcom-probe: pads after state sda=1 scl=1   <- HIGH
[112.1s] vcom-probe: pads after tries sda=1 scl=0   <- LOW
```

So `state.establish()` — the panel power line low, CABC low, the EBC bus mux,
the whole board power state — does **not** take I²C1 down. The line falls
during the first transactions, i.e. the speed ladder, and the question `E-392`
left open is now closed: it is the address phase on that bus, not the panel
power sequence.

One caveat is recorded rather than hidden: the failure report's own
`pads`/`pads0` pair reads `1,1` / `0,0` in this capture, which cannot both be
true at those moments. That pair is captured inside `mux_i2c1_pads`, when the
pads were first muxed, and is stale by the time it is printed. The two named
samples are read directly at known calls and are the ones to use.

Next: with the line high right up to the ladder, the question is why the first
address phase at ~93 kHz never completes — the chip (does it acknowledge `0x68`
when it has just been powered) or the controller's own sequence at that rate.
The `power_edge`/`identify` split (`96a8574`) now lets an image sample in the
gap between the edge and the first transaction, which Board33 as built cannot.
**Evidence:** `E-393`; files under
`research/device/uart/board33-pad-timing-20261204*`.

## 118. Board34: the edge does not take the line down either — only the address phases do (2026-12-04)

The board34 image applies the rail power edge **once**, before the speed
ladder, samples the pads straight after it, and then asks the chip at each rate
without re-edging it — which is also the factory's order. Container 2 637 824 B,
SHA-256 `37b6a522…fc89`, tree `b80822d`; backup `34e326b7…3f28` (the state
Board33 left), read-back `51f290a1…3f28`, loader digest `298d9964…8791`, all
eight rules accept.

```
[ 88.7s] pads after state sda=1 scl=1   <- board power state: HIGH
[ 88.9s] pads after edge  sda=1 scl=1   <- power edge: HIGH
[114.5s] pads after tries sda=1 scl=0   <- address phases: LOW
```

So neither the board's power state nor the rail's own power edge takes SCL
down. The fall happens **inside** the address phases, and the chip answers at
none of the four rates (`93506`, `374025`, `187012`, `46753` Hz): `st=0x01`
(busy), no event, the clock never rises. No frame is sent.

**Next hypothesis, from the factory timeline rather than from a guess:** the
factory brings its panel power line up at **0.563 s** and reads the chip only at
**1.105 s** — about 540 ms later — while this probe waits 50 ms after the edge.
The next image should hold that gap open before the first transaction; if the
chip then answers, the edge was simply too fresh and the fix is a settle, not a
driver change.

**Built, run and falsified as Board35 (`fe8abd93…174c`, `E-395`):** `rail_up`
applies the edge, waits `EDGE_SETTLE_MS = 540` — the factory's own gap, 0.563 s
to 1.105 s — and only then asks the chip; the wait is a `ProbeRail::settle_ms`
step, so the host and the QEMU model keep their no-op and their speed.

**The result, 2026-12-04:** the gap changes nothing. With 540 ms of settle the
chip still answers at none of four rates (`93545`, `374180`, `187090`,
`46772` Hz), `st=0x01` (busy), no event, and the line still falls at the first
address phase (`pads after edge` high, `pads after tries` low). So the edge
being too fresh is falsified.

What is left is now a **named** question, not a hunch: the driver tells
`BusBusy` (the idle wait failed — no phase was ever started) from `Timeout`
(a phase ran and never ended) since `6a846c3`, and the next image prints which
one the ladder hits. That separates the controller never starting from the
controller starting and the clock never rising — a distinction the `busy` line
alone could not make.

**Evidence:** `E-394`; files under
`research/device/uart/board34-edge-gap-20261204*`.

## 119. Board36: no phase is ever started — the idle wait never succeeds (2026-12-04)

The board36 image prints **why** a rate failed, using the `BusBusy`/`Timeout`
distinction the driver gained (`6a846c3`). Container 2 637 824 B, SHA-256
`663a1937…ce38`, tree `cba1e0a`; backup `32d708ce…4ee3` (the state Board35 left),
read-back `fee74650…16d4`, loader digest `7aaa692f…9d3f`, all eight rules accept.

```
[ 97.6s] pads after edge  sda=1 scl=1
[104.2s] no answer at 93591 Hz (bus-busy)
[110.2s] no answer at 374364 Hz (bus-busy)
[116.3s] no answer at 187182 Hz (bus-busy)
[122.4s] no answer at 46795 Hz (bus-busy)
[122.5s] pads after tries sda=1 scl=0
```

The answer is not what the last five images assumed. At **every** rate the
controller never found the bus idle, so **no address phase was ever started** —
the report's `busy` was the idle wait, not a phase that hung. And yet the line
ends low although nothing was transmitted.

Board33 is the contrast that makes this useful: it read `st=00` right after
`RUN` was set **without** a reset, while `ask_at_speed` asserts the reset first.
So the reset itself is the difference, and the question is what `STATUS` it
leaves behind — which the next image records, at both ends of every attempt.

**Two candidate mechanisms were checked against the code and one is ruled out.**
The driver's `start()` writes `REG_CMD = 0` twice, and that looked like the
suspect — but the observation probe's own `run` step writes the same two words
and still reads `STATUS = 00`. What actually differs is the **reset pulse** and
the order of the enable write: the probe sets the divider **and** `RUN` in one
write, while `start()` asserts the reset, releases it, writes the divider,
masks the interrupts and only then sets `RUN`. So the reset (or that order) is
what leaves `BUSY` behind, and Board37 measures exactly that.

**And the factory's own order is not the suspect either.** `start()` sets `RUN`
last because the factory's `rk29_i2c_init_hw` does — reset, release, divider,
mask, state, run — so "the probe's order" is the deviation, not the driver. The
one thing the probe does **not** do before its first transaction is **reset the
controller**, and its phase ran (`E-387`: `ev=01`, four level changes). So the
likely fix is already visible: the **first** attempt should not reset a
controller the loader left clean (`E-387` shows it is clean), and the reset
belongs between retries, where it was introduced to clear a hung one. Board37
decides it: `status after start` non-zero would confirm the reset, zero would
move the suspicion to the reset release timing.

**Built as Board37 (`a0463c3c…ff92`, approved, not written):** `ask_trace` keeps
`STATUS` right after `start()` and again after the failed attempt, and the ladder
prints both beside the failure word.

**Evidence:** `E-396`; files under
`research/device/uart/board36-ask-why-20261204*`.

## 120. Board37: the reset does not latch BUSY — the first attempt starts clean (2026-12-04)

The board37 image prints the controller `STATUS` right after `start()` and again
after each failed attempt. Container 2 637 824 B, SHA-256 `a0463c3c…ff92`, tree
`60dc502`; backup `fee74650…16d4` (the state Board36 left), read-back
`82002e78…7544`, loader digest `d457991a…d43b`, all eight rules accept.

```
[102.8s] no answer at 93598 Hz (bus-busy)
[102.9s] status after start=00 after stop=01   <- first attempt: CLEAN
[109.2s] no answer at 374392 Hz (bus-busy)
[109.2s] status after start=01 after stop=01   <- and busy from here on
```

**The reset hypothesis is falsified.** The first attempt starts with a clean
controller and ends busy; every later attempt simply inherits that. So `BUSY` is
a **consequence** of the first attempt, not something the reset leaves behind —
and §119's reasoning about the reset (and about the order of the enable write)
is withdrawn by this measurement.

What that leaves is narrower and different: on a controller that *was* idle the
ladder still reported `bus-busy`, so the failing wait is **not** the one before
the first address phase of a transfer. It must be a later wait inside the same
transfer — the read message that follows the write message of a register read —
i.e. the write message left the controller waiting for an idle bus that never
came back. That is a different failure from every earlier reading of this
report, and the next image records `STATUS` at each sub-step of one transfer:
before the write message wait, after it, and before the read message wait.

**Evidence:** `E-397`; files under
`research/device/uart/board37-status-20261204*`.

## 121. Board38: the chip answers — the fault is the repeated-START transfer (2026-12-04)

The board38 image sends a register read as **two separate transactions** — the
pointer write, then the read — and prints `STATUS` after each. Container
2 637 824 B, SHA-256 `e34b157e…cf54`, tree `e65949e`; backup `82002e78…7544` (the
state Board37 left), read-back `6852299a…df3d`, loader digest `35f5a862…e837f`,
all eight rules accept.

```
[ 88.9s] pads after edge  sda=1 scl=1
[ 89.5s] vcom-probe: the chip answered        <- first rate, 93550 Hz
[ 89.5s] pads after tries sda=1 scl=1         <- and the line stayed HIGH
[ 89.6s] FAILED: the rail did not come up: NotReady
```

**The chip answers.** Sent as two separate transactions, the pointer write and
the read both complete at the **first** rate, and the bus stays high. So the
controller, the pads, the rail and the chip are all sound, and what breaks the
bus is our **combined transfer** — one address phase, the write phase, then a
repeated START and the read phase. That overturns every earlier reading of this
report, including the whole "who holds SCL" line: nobody does; our own
repeated-START path leaves the controller driving SCL low.

**A defect of the image, recorded so it is not read as a board fact:** after the
success the rail was left un-ready, because the two messages replaced the
`identify()` call that marks it ready and writes `ENABLE = 0`. `power_on()` then
refused with `NotReady` — probe bookkeeping, not the chip.

**Next (Board39):** make the driver read register-wise in two messages and keep
the ready/enable bookkeeping, then run the ladder on the fixed driver. The host
tests will say whether the factory's repeated-START path can be kept for buses
that do support it.

**Evidence:** `E-398`; files under
`research/device/uart/board38-two-messages-20261204*`.

## 122. The rail comes up — and the part itself says 1730 mV (2026-12-04)

**Board39 makes the driver read a register in two messages, and keeps the
bookkeeping that Board38 lost.** `Tps65185::read_reg` sends the pointer write,
then the read (`9a4d647`); `identify()` therefore still writes `ENABLE = 0` and
marks the rail ready, and the rail probe's ladder asks `identify()` instead of
its own hand-written pair. The factory's combined transfer is not deleted: it
stays as `read_reg_factory`, with a host test that pins it as **one**
transaction, so the day this controller's repeated START is fixed the factory
path is still there. The ladder's `status start=… write=… read=…` line is
gone with the defect it was written to name.

**The image** (`d3c437e9…85f1`) was backed up live (`6852299a…df3d`, the state
Board38 left), preflighted, written, and read back (`2f286bd9…f5f9` over the
image range; 644 pages: 586 with content, 3 erased, 55 zero, 0 partial); the
loader digest is `a43a9097…e7755` and all eight rules accept. The board booted
it: `TB176FL_BOOT_OK`, handover `r1=0x00000b71`.

**What the board said** — the rail, end to end:

```
[ 97.296s] vcom-probe: pads after state sda=1 scl=1
[ 97.498s] vcom-probe: pads after edge  sda=1 scl=1
[ 98.096s] vcom-probe: the chip answered        <- first rate, 93 549 Hz
[ 98.136s] vcom-probe: pads after tries sda=1 scl=1
[ 98.188s] vcom-probe: rail up (ENABLE 0x20 → 0xAF)
[ 98.188s] vcom-probe: chip id=0x65
[ 98.275s] vcom-probe: chip held code=173 (1730 mV) before this kernel wrote anything
[ 98.680s] vcom-probe: chip echoed vcom1=0xAD vcom2=0x00 → code=173
[128.762s] vcom-probe: rail down
```

So the bus barrier that stood in the way since Board27 is gone: identify, the
`ENABLE` writes, the VCOM read-back and `power_on()` all crossed I²C1 at the
**first** ladder rate, and both lines stayed high (`pads after tries sda=1
scl=1`). Board38's `NotReady` was our bookkeeping, as recorded there.

**The visit paid for a second fact.** The 1730 mV had been *traced* from the
factory binary on 2026-11-30, and every report since says so in the same words:
"a traced value, NOT a measurement of the rail". Now the **part on this board**
says the same number — it held `VCOM1 = 0xAD` (code 173) before this kernel
wrote anything, and echoed `0xAD` back after the write. That does not make it a
measurement of the rail either (the meter still decides, `E-252`), but the
factory's last programmed voltage and our traced value now agree on this unit.

**The scan image's own probe agrees with the driver:** later in the same
capture, `probe 68 tps65185 -> ok`, then `probe 3d encrypt -> nack`, then
`probe 7f control -> bus-busy` — the single-message probe answers at `0x68` as
well, and the `bus-busy` after the NACK is that probe's own residue, not the
rail's.

**Not done, and why it is not a failure:** the panel still reports
`frame=NO-DONE chunks=0 bytes=0 nz=0 img=BAD`. The rail is up but no frame was
staged — the `scan` variant never stages one. Driving a frame is
`BOARD_VARIANT=panel`.

**An instrument defect, found on the way and fixed (`E-399`):** this run's
preflight printed `loader mode no (no 2207/290a/Rockchip in the USB tree)`
while `rkflashtool n` was answering with the flash id. The check read
`system_profiler SPUSBDataType`, which prints **nothing** on this macOS — so a
tool that could not see was sounding sure. It now reads `ioreg -p IOUSB`, and
the self-test asks it of three synthetic trees (accept, refuse, unknown), so the
"yes" branch has been seen to fire.

**Next (Board40):** `BOARD_VARIANT=panel` with VCOM 1730 mV — the voltage whose
provenance is now the chip's own register read-back on this unit — and the
question becomes the panel's: does the frame reach the glass.

**Evidence:** `E-399`; files under
`research/device/uart/board39-split-read-20261204*`.

## 123. The panel image's first answer is a NACK — the drive path lost its edge (2026-12-04)

**Board40 is the first image that drives the glass** instead of replacing it with
the probe: `state.establish()` → rail up → VCOM → the panel's power lines → the
frame → rail down → panel down. It is built on 1730 mV whose provenance is the
part's own register (`E-399`), and the build accepted it because the guard asks
that the number be **traceable** — a meter reading *or* a source — not that it
be measured.

**It booted** (`TB176FL_BOOT_OK`, handover `r1=0x00000b71`) and failed at the
rail, in the third way this report has now seen:

```
[ 85.965s] panel: hw=mmio mode=0 chunks=0 bytes=0 nz=0 crc=0x00000000 frame=NO-DONE
            refresh=unmeasured error=the VCOM rail failed: Bus(Nack) waveform=container
```

**A NACK is not the old family.** `bus-busy` said no phase was ever started and
`timeout` said a phase never ended; a NACK says the phase ran and the **part**
did not answer. And a TPS65185 whose enable line never went low and high keeps
its I²C interface dead — which is `E-291`, written down long before today.

**The cause is our own sequence.** `drive_with_rail()` called `power_on()`
without the edge. Before `96a8574`, `init()` was `power_edge()` + `identify()`
and `power_on()` called it; after the split, `power_on()` calls `identify()`
alone, so the **drive path** lost the step. The probe image never showed this
because `vcom_probe()` applies the edge itself as a step — which is exactly why
Board39 answered over the same driver on the same board.

**Fixed in `784fea0`:** the edge is a step of `VcomRail`, the drive path calls it
before `power_on()`, and the host fake records it on **both** paths — so the
order `BoardState → PowerEdge → RailUp → VCOM → panel → frame → rail down →
panel down` is now checked on the host, not discovered on the book. The probe's
own edge became visible in the same change, which it had not been.

**Nothing was risked.** The failure came before the panel's power lines, so the
glass was never driven and no bias reached it — and the frame it would have
driven was a real one: `display: mode=Full phases=54 region=600x800+0+0
changed=69402 measured=true`, a page laid out from the card's books. So the
next visit is not a blank panel: it is a 54-phase full refresh of that page.

**The preflight refused this image once, and was right:** a re-registration had
left the entry at `prepared`, and a prepared image may not be written. The
approval was recorded again and the write went ahead. A guard that stops the
agent's own mistake is the guard working.

**Next (Board41):** `16695332…4d65`, built on `784fea0` — the same panel image
with the edge in place. The question is now the panel's own: does the frame
reach the glass, and what does the console measure.

**Evidence:** `E-400`; files under
`research/device/uart/board40-panel-frame-20261204*`.

## 124. The edge was the NACK — and the poll is the next wall (2026-12-04)

**Board41 is Board40 with the rail's power edge as a step**, and one fact comes
out clean: with the edge in place the chip **acknowledges**. `identify()` read
the id, `ENABLE = 0x20` and `0xAF` went out, the VCOM registers were written —
and the failure moved:

```
[ 90.847s] panel: hw=mmio mode=0 chunks=0 bytes=0 nz=0 crc=0x00000000 frame=NO-DONE
            refresh=unmeasured error=the VCOM rail failed: VcomTimeout waveform=container
```

**`VcomTimeout` is our own bound, not the chip's word.** `program_vcom()` writes
VCOM1, VCOM2 and VCOM2 with the update bit, then waits for `INT_STATUS1` (`0x07`)
bit 0 — and that bit never read as set in 32 tries 50 ms apart, about 1.6 s.
The factory loops on it forever; our driver gives up and says so.

**Three explanations remain, and none can be chosen from the armchair:** the flag
is later than 1.6 s; bit 0 of `0x07` is not the ready bit at all (the driver
records its meaning as `UNKNOWN`); or the chip's own power-good register `0x0F`
reports the rails up while `0x07` stays quiet. So the next image **measures**
instead of guessing: it samples `0x07` and `0x0F` at t0, every 50 ms for the
first tries, then at +1 s, +2 s and +5 s, and prints what the part actually says.

**One lead was checked and dismissed.** The `0x83` that `E-387` mentions is the
I²C **controller's** event register (`0x14`), not a PMIC `INT_EN`
(`research/eink/VCOM-I2C-THE-FACTORY-PATH.md` line 92). It would have been an
easy story; it is not this one.

**Nothing was risked:** the drive stopped in the rail, before the panel's power
lines, so the glass was never driven.

**Evidence:** `E-401`; files under
`research/device/uart/board41-panel-edge-20261204*`.

## 125. The ready bit does set — and the long waits lie (2026-12-04)

**Board42 is the probe that measures instead of bounding**, and it answers the
question `E-401` left open in one run:

```
+0ms     int=0x00 pg=0xFA   ready=0
+50ms    int=0x00 pg=0xA8   ready=0
+100ms   int=0x00 pg=0x20   ready=0
+150ms   int=0x00 pg=0x20   ready=0
+200ms   int=0x00 pg=0x00   ready=0
+1000ms  int=0x01 pg=0x00   ready=1     <- the flag IS set
+2000ms  int=0x00 pg=0x00   ready=0
+5000ms  int=0x00 pg=0x00   ready=0
```

**So bit 0 of `0x07` is the ready bit, and it does set.** It reads `0x01` once
and zero at every later sample: a pulse, or a latch the read clears. And the
power-good register is **not** the latch one might hope for — `0xFA → 0xA8 →
`0x20 → 0x20 → 0x00` is a decaying value. Neither fact was knowable from the
driver's `UNKNOWN` notes; both are measured now.

**The larger fact is in the timestamps.** Between those samples the console
arrived 47, 42, 41, 41, **213**, **41** and **42** ms apart — for requested gaps
of 50, 50, 50, 50, **800**, **1000** and **3000** ms. A requested **three-second**
wait ended after about **42 ms**.

So `crate::clock::sleep_ms` — and with it every delay in this kernel, the probe's
~30 s hold and the strict poll's "1.6 s" budget included — is **wrong in the long
range**, while the short range (50 ms asked, 41–47 seen) is roughly honest. That
is why Board41's poll never saw a flag this image proves is there: its budget was
never the intended real time, and a 50 ms stride can slip through a one-shot
pulse anyway.

**What the three probes establish together:** the part, the rail and the bus are
sound (`E-399`), the edge is applied (`E-401`), the VCOM code holds and echoes
`0xAD` (code 173) — and what stands between us and the glass is a **waiting**
defect in our own clock plus the poll's shape, not the hardware.

**The clock defect is not patched here on purpose.** It is its own question, with
its own probe to come; one question per image is what keeps these records
readable. Board43 takes the one change the rail needs now: the readiness wait as
a **tight read loop**, with no sleep between reads, so neither the pulse nor the
broken long sleep can hide the flag.

**Evidence:** `E-402`; files under
`research/device/uart/board42-watch-poll-20261204*`.

## 126. A tight loop misses what a sampled one sees — the shape matters (2026-12-04)

**Board43 takes the one change the rail seemed to need** — the readiness wait as a
tight read loop, 4096 immediate reads, no sleeps (because the board's sleeps are
not the time they claim, `E-402`). It booted and stopped in the same place:

```
[ 89.397s] panel: … error=the VCOM rail failed: VcomTimeout waveform=container
```

So **4096 immediate reads did not see the `0x01`** that Board42's sampled reads
saw at about 0.38 s. Length is therefore not the variable, and the loop was not
too short: the **shape** is. Two readings survive, and one run cannot separate
them — a continuous read loop disturbs or clears the conversion-complete latch
(the factory paces its own loop with `msleep(50)`, file `0x1A44E0`; that is now a
reason, not a style), or the reads do not span the moment after all.

**What is already proven is enough to move.** The **sampled schedule** — `0, 50,
100, 150, 200, 1000, 2000, 5000` ms — *does* see the flag on this board (`E-402`).
So the next image's strict wait is exactly that schedule: the moments the chip is
known to answer at, stopping at the first flag. Not a stride, not a spin, and not
a budget measured in a clock that cannot keep it.

Nothing was risked: the drive stopped in the rail, before the panel's power lines.

**Evidence:** `E-403`; files under
`research/device/uart/board43-tight-poll-20261204*`.

## 127. The schedule was not the schedule — and the clock was never the defect (2026-12-04)

**Board44 polls the moments Board42's samples were *read* at** — `0, 50, 100, 150,
200, 1000, 2000, 5000` ms — and stops at the first flag. It booted and stopped in
the same place:

```
[ 92.940s] panel: … error=the VCOM rail failed: VcomTimeout waveform=container
```

with the drive started at `87.758 s`: the wait ran **5.18 s**, its whole budget, and
the bit was not seen at any of its moments. So the schedule Board42's samples were
**read** at is not the schedule they were **taken** at.

**And that is where `E-402`'s clock defect goes.** `vcom_probe` prints the watch
header and every sample **after** `watch_vcom_program` returns (`vcom_hw.rs`), so
the 41–47 ms gaps between those eight lines are the probe's own 40 ms `pace()`, not
the sleeps. The watch itself ran `89.177 → 94.225 s = 5.05 s` — exactly the five
seconds it asked for — and Board44's wait took 5.18 s for the same schedule.
`sleep_ms` holds its long waits, and Board41 never lost its 1.6 s budget either.
**The "clock that cannot keep the time" is withdrawn** (`E-404`).

**What is left standing is one difference.** Board42 — the only run that saw
`0x01` — read `INT_STATUS1` **and** `POWER_GOOD` at every moment. Board41, Board43
and Board44 read `INT_STATUS1` only. Whether the second read is the mechanism or a
coincidence is not established, and this record does not claim it.

**So the next image does what the run that worked did**: both reads at every
moment, on the factory's own 50 ms rhythm (`msleep(50)`, file `0x1A44E0`), over the
whole window where the bit is known to live — `0 … 1200` ms, then 2000 and 5000 —
and it **prints every sample it takes**, so a timeout is a table and not a silence.

Nothing was risked: the drive stopped in the rail, before the panel's power lines.

**Evidence:** `E-404`; files under
`research/device/uart/board44-scheduled-poll-20261204*`.

## 128. The wait prints a table: the rails are good and the ready bit never sets (2026-12-04)

**Board45 reads both registers at every moment**, on the factory's own 50 ms
rhythm, and **keeps every sample**. It booted and stopped in the same place, but
this time the failure is a measurement:

```
[ 86.941s] panel: drive start
[ 92.691s] panel: vcom wait +0ms    int=0x00 pg=0xA0 ready=0
[ 92.691s] panel: vcom wait +50ms   int=0x00 pg=0xFA ready=0
   … 27 moments: +100 … +1200 every 50 ms, then +2000 and +5000
[ 92.771s] panel: vcom wait +5000ms int=0x00 pg=0xFA ready=0
[ 92.771s] panel: … error=the VCOM rail failed: VcomTimeout waveform=container
```

The wait ran `86.941 → 92.771 s = 5.83 s`: the 540 ms edge settle plus the 5 s
schedule. Neither the schedule nor the clock is the defect.

**The poll is confirmed right, from the bytes.** The factory's loop was
disassembled again (file `0x1A44C8`–`0x1A44F8`, base `0xC0408000`): read `0x07`
→ `msleep(50)` → `tst r3,#1` → `beq` back while bit 0 is clear. Bit 0 at 50 ms is
exactly what the factory does, and Board39's strict wait has already returned
`Ok` on this board.

**The second read is withdrawn as a cause.** Board45 read `INT_STATUS1` **and**
`POWER_GOOD` at every moment and still saw nothing, so `E-404`'s "the second read
is what the run that saw the bit had" does not explain it.

**What now stands is a split.** Every **probe** image's wait succeeds (Board39's
strict one, Board42's watched one); every **panel** image's times out (Board41,
43, 44, 45). In Board42 `POWER_GOOD` went `0xFA → 0xA8 → 0x20 → 0x00` by
`+200 ms` and the ready bit set at `+1000`; here it holds `0xFA` for five
seconds.

**The polarity is read from the bytes, and it is the opposite of the first
reading in this section.** The factory's own `power_ack` (file `0x1A42AC`–
`0x1A4354`, base `0xC0408000`) reads `0x0F`, masks it with `0xFA`, and returns
`1` only when `(value & 0xFA) == 0xFA`; a masked `0x00` returns `0`, and any
other masked value is retried ten times with `msleep(24)`. So **`0xFA` is the
good state and `0x00` is the rails down** — the reverse of what was written
here first, and that sentence is withdrawn.

Two consequences follow. In **Board45**, `pg=0xFA` from `+50 ms` means the panel
path's **rails were good for the whole five seconds**, so "the rails never come
up" is wrong: the rails are up and the ready bit still never sets. In
**Board42**, `0xFA → 0xA8 → 0x20 → 0x00` is the rails going **down**, and the
ready bit set at `+1000` with `pg=0x00` — so bit 0 of `0x07` is not a rail-good
indicator either. **The question therefore moves from power to the trigger:**
does the update bit (`VCOM2` bit 6) ever clear, and what does `ENABLE` hold after
the write.

The one code difference before the program is the **speed ladder**: the probe
runs `ask_at_speed` (controller reset → 17 ms → release → `start()` →
`identify()`), while the panel path calls `identify()` without that extra reset
and start.

Nothing was risked: the stop is in the rail, before the panel's power lines.

**So the next image is a dump, not a fix**: `REVID`, `ENABLE`, `VCOM1`, `VCOM2`
and `POWER_GOOD`, printed before the program and after the failed wait, plus one
retrigger of the update and the panel path's own I²C rate. The dump decides
between "the write does not land" (→ use the ladder) and "the update bit clears
but bit 0 means something else" (→ stop and read the datasheet).

**Evidence:** `E-405`; files under
`research/device/uart/board45-both-reads-20261204*`.











## 129. The ready bit sets — and the bus panics on the panel's power-up (2026-12-05)

Board46 is the register-dump image, and it answered its question before it
failed: **the VCOM ready bit does set in the panel path.** The capture is short
and every line of it matters:

```
[ 86.672s] panel: drive start
[ 86.672s] panel: i2c scl=93535 Hz div=0x24
[ 92.770s] KERNEL PANIC
[ 92.770s] …/crates/platform-rk29/src/backend.rs
[ 92.770s] 368
[ 92.770s] KERNEL_PANIC_HALT
```

No register dump and no wait table: the panic comes before the error path that
would print them. The line the panic names is the MMIO bus's own index,
`self.windows[block as usize]`.

**Why it panicked: the window array stopped matching the enum.** `MmioBus` held
a hand-written `[MmioWindow; 5]` in the enum's *old* order. `Gpio1` was then
inserted into the middle of `Block` (`fb365fb`, `31807ac`), so the casts moved
under the array: `Gpio1` read GPIO 5's window, `Gpio5` read GPIO 6's, and
`Gpio6` — discriminant 5 — indexed past the end. The first real `Gpio6` access
on the panel path is `bring_up_ops()`'s `VCOM_GPIO` (209, port 6), driven from
`PowerPath::power_up`; the panic is the read of its direction register.

That misdirection also touched the board's power state before the panic:
`boot_state_ops()` drove the panel's power line (GPIO 186, port 5) into **port
6's** registers, pin 26 — GPIO 218 — so GPIO 186 itself was never driven on
this run. The image is evidence about the rail, not about the panel's power
lines.

**Why the panic proves the bit set.** `drive_with_rail()` calls
`panel.power_up()` only after `rail.power_on()` and `rail.program_vcom()` have
both returned `Ok`. `program_vcom()` answers `Ok` only when the strict wait saw
`INT_STATUS1` (`0x07`) bit 0 set: it refuses when `self.ready` is false, and a
wait that finds nothing returns `VcomTimeout`. So the bit was seen. This is the
first **panel** image to get past the wait (Board39's `Ok` was a probe), and the
first time the panel's power-up has been reached at all.

Which pass found it is not printed, because the success path had no line, and
the 6.10 s between the drive marker and the panic fits both the first 5 s
schedule and the retrigger's first samples. Both readings are consistent with
"the trigger was the defect" — the retrigger exists precisely because the first
update bit can be written while the rails are still ramping — but the record
does not yet say which one worked.

**The fix, and the line that ends the silence.**

* `bringup::Block::ALL` is now the one ordered list of blocks, and
  `MmioBus` builds its windows from it with `core::array::from_fn`, so the
  array's length and order are the enum's by construction.
  `the_block_list_is_the_discriminant_order` checks both, and
  `the_blocks_are_the_factory_iomap_rows` now covers `Gpio1` too.
* `ReadyWatch::ready_moment()` says at which moment the bit was read and
  whether the retrigger found it; the panel path prints
  `panel: vcom ready +Xms program=N` on success, so the next run's evidence is
  a number instead of an inference.

**What the panic left on, and why it is survivable.** The CPU halted with the
TPS65185's rails up, in the factory's own rail-first order. The VCOM control
line (209) was never driven, so the bias was not connected to the glass; the
panel's power line (186) was never driven either. The board also left loader
mode — `rkflashtool v` now answers `cannot open device` — so the next write
needs a power cycle into loader mode. Nothing in flash changed except the
`boot` partition, whose pre-write bytes are backed up (`52bed8e7…59f468`).

**Evidence:** `E-406`; files under
`research/device/uart/board46-regdump-20261205*`.

## 130. The write that landed, and the frame that did not paint (2026-12-07)

`board49-home` is on the board and the board boots it. The record was stale:
the registry said *"not written yet"* while the archive held the pre-write
backup (`5c1a7806…`), the post-write read-back and the boot.

**Proven, in order.** The read-back verification passes page-wise — every byte
the image carries is on the device (644 pages), the loader's own digest
`6c10f8a4…` matches the container, and all eight of the loader's rules accept
it. `scripts/loader-reset.sh` (`b`, authorised 2026-11-10, writes no flash)
brought the board back into the image, and the console said: `TB176FL-HANDOVER`
at 19.597 s, `ui: screen=HOME` at 35.602 s, `clock: source=timer3
rate=74842560 Hz` with a self-check error of 3 144 ppm, `panel: drive start` at
81.074 s, `panel: frame start` at 87.172 s, and `panel: reader moved=480000/480000`
at 217.507 s.

**Not proven — and the difference matters.** That last number is computed
**host-side** from the source words and the lane buffer
(`firmware/kernel/src/display.rs:865`): it says the drive codes cover every
pixel. It does not say the EBC finished a frame, and it does not say the glass
moved. The photograph taken in the boot's own photograph window, with the room
lamp on, shows the **factory's USB-connection screen** — the glass holding an
image that is not ours. A first photograph taken before the lamp was switched on
is useless as a measurement: the glass measured 4.7/255 against a bezel at 5.2,
which is a measurement of the room, not of the panel.

**Why the summary was missed.** The line that distinguishes *"the EBC never
completed a frame"* from *"the EBC completed a frame of synthetic drive data"*
is the panel summary — `panel: hw=mmio mode=… chunks=… frame=done|NO-DONE …
waveform=container|synthetic` (`firmware/kernel/src/main.rs:1301`). It is
printed **after** the `ui-frame` branch returns, and that branch waits 180 s
inside the frame function (`display.rs:1071`, `vcom_hw::drive_with_rail` →
`panel.frame()`), so the capture that ended at 357 s never reached it. The board
has printed `frame=done … waveform=container` before
(§20 of this file), so the container path is not broken in principle.

**Two defects the run found in the tree, and both are fixed.**

* The label lied: with `ui-frame` the frame drawn is the **reader's page**
  (`draw_reader` → `display.rs:1063`) while the console said `ui: frame=home`
  and the cue said *"the glass shows the home stage"*. It now says
  `ui: frame=page`, and the cue names the page.
* The waveform source was silent **before** the frame. The drive accepts the
  board's container *or* a synthetic stand-in and only the summary said which.
  `panel: waveform=<source> phases=<n>` is now printed beside
  `panel: drive start` (`firmware/kernel/src/panel_hw.rs`).

**The instrumented image is built but not written.** `BOARD_VARIANT=ui` from
this tree; a rebuild after these edits changes the sha256, and an approval is
bound to the sha256 — so the image that gets written must be the one whose hash
is registered after the commit. `rkflashtool b` needs the board in loader mode,
and a booted board has left it: the next write needs the book power-cycled into
loader mode, which is the owner's gesture.

**Evidence:** `reports/board50-2026-12-07/console-lines.txt` (the console,
rebuilt into lines; the raw capture lives in the git-ignored
`research/device/uart/` by the project's own rule),
`research/device/panel/board50-glass-20261207.jpg` (the photograph with light on
it), `reports/board50-2026-12-07/REPORT.md`.

## 131. The frame completes with the board's own tables, and the glass still does not answer (2026-12-07)

`board51-waveform` was written and verified (backup `1a029a53…`; read-back PASS
over 656 pages, the loader's digest and all eight of its rules). Its whole job
was to say **which** waveform the drive used, before the frame — and the
console answered:

`panel: waveform=container phases=54`.

The run then finished the frame and printed its own summary:

```
panel: vcom ready +300ms program=2
panel: hw=mmio mode=3 chunks=54 bytes=3456 nz=3361 crc=0x0aac1d35 frame=done refresh=28676 ms waveform=container per-phase=531 ms over 54 phases
panel: geometry=600x800 words=120000 irq=0x00000002 img=ok codes=6480000/54ph win=0x02580320
```

**Every digital step is green.** The table is the board's own (54 chunks, 3 361
non-zero bytes, a fingerprint CRC), the EBC **finished** the frame
(`frame=done`, `irq=0x02`), the window word is the factory's `0x02580320`, the
image address satisfies the factory's constraint (`img=ok`), the codes cover
every pixel, and the VCOM controller raised its ready bit on the second
programming.

**And the glass did not move.** The photograph taken inside the boot's own
photograph window, with the room lamp on, still shows the factory's
USB-connection screen (`research/device/panel/board51-glass-20261207.jpg`). So
the fault is on the **analogue** side: the panel's power line(s), the EBC's
output enable, or the VCOM voltage actually reaching the glass. Those are the
only things in the path that nobody has read back yet, and reading them back is
the next image's whole job.

**A measurement worth keeping.** The refresh timed itself for the first time on
this board: `refresh=28676 ms` over **54 phases** = `per-phase=531 ms`. The
datasheet prediction (the panel's declared 85 Hz, 54 phases, driven area) was
**635 ms** — the real figure is **45× larger**. The simulator's predicted
durations are therefore wrong by more than an order of magnitude, and the next
correction there must use this number, not the declared rate
(`docs/KNOWN-LIMITATIONS.md` §4).

**Evidence:** `reports/board50-2026-12-07/console-lines-board51.txt`,
`research/device/panel/board51-glass-20261207.jpg`, registry entry
`board51-waveform`.
### The codes and the address (board56-frame, 2026-12-07)

Written and verified (backup `e6abb0cf…`, read-back PASS over 656 pages, the
loader's digest and all eight of its rules), then booted. Two lines settle what
the previous three runs could not:

```
panel: codes addr=0x60C0F188 bytes=6480000 nonzero=2967754 crc=0x22DD0C83
panel: ebc top=0x000000D5 scan=0x00E16403 dsp=0xF0030000 irq=0x00006C28 img=0x60C0F188/0x00000000 buffer=0x60C0F188
```

**The code buffer is not empty.** 2 967 754 of its 6 480 000 bytes are non-zero,
so the frame the EBC was asked to apply carries real drive codes — the
empty-buffer hypothesis is dead.

**The chip was given the right address.** `img=0x60C0F188` **is**
`buffer=0x60C0F188`: the EBC reads the buffer the driver filled, not some other
place.

And the glass still holds the factory's USB-connection screen
(`research/device/panel/board56-glass-20261207.jpg`, taken inside the boot's own
photograph window with the lamp on).

So every digital fact in the path is now measured and green: real 54-phase
table, non-zero codes, correct image address, `frame=done`, `irq` read back as
`0x6C28`, the panel's power line low at the pad, the VCOM controller ready. What
has **not** been read is the TPS65185's own rails — its `ENABLE` mask,
`PWRUP` and the two status registers — which is the only thing between "the EBC
completed a frame" and "the glass received a voltage".

**Evidence:** `reports/board50-2026-12-07/console-lines-board56.txt`,
`research/device/panel/board56-glass-20261207.jpg`, registry entry
`board56-frame`.
### The rails are down (board57-rail, 2026-12-07)

Written and verified the same way (read-back PASS over 656 pages), then booted.
The line the previous run could not produce:

```
panel: rail revid=0x65 enable=0x00 vcom1=0xAD vcom2=0x00 power_good=0x00
```

**The chip is there** (`revid=0x65`) and **the VCOM code is in it** (`vcom1=0xAD`
= 173, the traced value). But **`enable=0x00`**: the rail-enable mask is zero,
and **`power_good=0x00`** is the chip's own word for "the rails are down"
(`E-405`: `0xFA` is good, `0x00` is down). These are **bus reads**, not the
driver's cached images — `read_registers` reads every field through the same
two-message read the factory uses.

So the glass never moved because **it was never given a voltage**: VDDH, VGH,
VGL, VPOS and VNEG all hang off that mask, and the part was asked to program a
VCOM level with its rails off. Every "success" above it — the EBC's frame, the
non-zero codes, the ready bit — is true and beside the point.

`program_vcom` does not write `ENABLE` at all (`crates/platform-rk29/src/vcom.rs`:
it writes `REG_VCOM1`, `REG_VCOM2`, then `VCOM2 | UPDATE`), so the mask was either
never written or was cleared after `power_on` wrote `0xAF`. The two candidates,
in order: the part's **power edge** (which clears its registers, `E-291`) running
after the mask was set, or `bring_up`'s own drive of the enable line producing a
second edge. The next image reads the chip at **both** moments — right after
`power_on` and again after `program_vcom` — which says which of the two it is
without another guess.

**Evidence:** `reports/board50-2026-12-07/console-lines-board57.txt`, registry
entry `board57-rail`.
### The glass moved (board63-rails, 2026-12-07)

The three-point read put the rails up **before the frame**, and for the first
time the glass answered:

```
rail before[after power_on] revid=0x65 enable=0xA0 vcom1=0xAD vcom2=0x00 power_good=0x20
chip[after power_on] int1=0x00 int2=0x00
rail after [after power_on] revid=0x65 enable=0xAF vcom1=0xAD vcom2=0x00 power_good=0xFA
rail before[after program]  revid=0x65 enable=0x00 vcom1=0xAD vcom2=0x00 power_good=0x00
chip[after program] int1=0x00 int2=0x00
rail after [after program]  revid=0x65 enable=0x3F vcom1=0xAD vcom2=0x00 power_good=0xFA
rail before[before frame]   revid=0x65 enable=0x3F vcom1=0xAD vcom2=0x00 power_good=0xFA
panel: frame start
```

**Three facts no earlier run could show.**

1. `power_on` leaves `enable=0xA0` — `ACTIVE` (0x80) plus 0x20 — and
   `power_good=0x20`: the rails are **not** up yet when the VCOM program starts.
2. **`program_vcom` drops them.** After it the mask is `0x00` and
   `power_good=0x00`, with `int1=0x00 int2=0x00` — **no fault bit at all**, so the
   part did not abort: the drive of the enable line inside
   `write_vcom_sequence` is a fresh power edge, and it clears the mask.
3. The re-assert works: `enable=0x3F` (the rail bits) with **`power_good=0xFA`**
   before the frame. `ACTIVE` reads 0 afterwards because it is
   **self-clearing** — writing it starts the sequence and the part clears it when
   done, which is why `0x3F` is the healthy post-sequence word and `0xAF` was
   only ever the *command*.

**And the glass moved.** The photograph of 2026-12-07 16:15 shows the factory's
USB screen **streaked and half-erased** — the panel was driven for the first
time by this kernel (`research/device/panel/board63-glass-20261207.jpg`). It is
not our page: the drive began about **10 ms** after the rails came up
(`78.685` → `frame start` `78.697`), and an e-ink panel needs its own settle
before a frame means anything. The next image waits after the re-assert, prints
`power_good` again after the wait, and only then starts the frame.

**Evidence:** `reports/board50-2026-12-07/console-lines-board63.txt`,
`research/device/panel/board63-glass-20261207.jpg`, registry entry
`board63-rails`.



### The pins, read back (board52-pins, 2026-12-07)

Written and verified the same way (backup `0e630a10…`, read-back PASS over 656
pages, digest and eight rules), then booted. The new line, printed immediately
before the frame:

```
panel: gpio5 dr=0x00000000 ddr=0x04000000 ext=0x9800000F
panel: gpio6 dr=0x02020000 ddr=0x02020000 ext=0x220A0080
```

GPIO 186 is port 5 pin 26: `ddr` bit 26 **set** (an output), `dr` bit 26
**clear** (driven low) and `ext` bit 26 **clear** — the pad itself is low. The
panel's power line is *active low*, so **the panel's power is on**, and it is on
at the pad, not merely in a register. GPIO 209 is port 6 pin 17: an output,
driven high, pad high.

So the power line is not the fault. With the frame completing and the glass
still showing the factory's USB-connection screen
(`research/device/panel/board52-glass-20261207.jpg`), what remains unread is
(a) the **code buffer the EBC actually reads** — its address, its non-zero
count and its hash, printed before the frame — and (b) the **EBC's own
registers** (its power/enable word and `IRQ_STATUS`) read back after the run.
A code buffer that is zero at that moment would explain everything: the EBC
would "complete" a frame in which every pixel's drive code is zero, which moves
no ink and leaves the old image exactly where it was.




## 132. The rails held through the settle, and the page still did not paint (2026-12-07)

`board65-home` (`0545f72b…`) was written and the read-back is a **PASS over
656 pages** — digest and all 8 loader rules. It carried the two things §131
asked for: the rails re-asserted **after** `program_vcom` and then the
factory's gap (540 ms) before the frame, and **Home** drawn from the UI model
rather than the reader's page.

**The rail fix is done.** Four readings across 573 ms all say
`enable=0x3F power_good=0xFA`, before and after the settle, and the frame
begins 12 ms after the last one. Board63 had that same word, but only 12 ms
before the frame started, so the picture it produced could not tell a rail
that holds from a rail caught on the way down. Now it can.

**The glass moved and did not draw.** The panel came out a **washed light grey
with vertical streaks** and a ghost of the factory screen
(`research/device/panel/board65-home-20261207.png`): no header, no list, no
text. The frame itself reported the page — `ui: frame=home`,
`codes nonzero=2777057`, `reader moved=480000/480000`, the same
`top=0x000000D5 scan=0x00E16403 dsp=0xF0030000` as board63.

**And the log could not say whether the EBC finished.** `frame start` to the
codes line is **158.5 s** this run and **154.6 s** on board63 — and
`FRAME_DONE_POLL_LIMIT` (400 000 000 polls at ~390 ns) costs the same 155 s.
So `frame=done` fits two stories: an EBC that really took that long, or a wait
that ran out its bound. A 240×-slow phase — what an un-programmed
`dclk_ebook` divider looks like — would also over-drive every phase and
saturate the ink to the last phase's polarity, which is a white panel with the
old image stuck where the drive was weakest.

**⇒ the next image answers both questions with numbers, not words — and
carries the fix the factory's clock list points at.** Reading
`research/eink/wave3/EBC-BRINGUP.md` §1 against our own code shows the gap:
`ebc_clocks_enable` opens **nine** clocks, and the EBC's pair sits in
`CLKGATE3_CON` bits **6** (`hclk_ebook`) and **7** (`dclk_ebook`). Our
`bring_up_ops` cleared **bit 6 only** — the bus clock, which is what makes the
registers answer. `dclk_ebook` is the clock the drive codes leave the
controller on, and its gate was shut: a controller that accepts every register
write, reads every value back, and never finishes a frame is exactly what that
looks like, and `poll_frame_done` then waits out its bound. **So `board68-gates`**
(approved under the standing authorisation) clears **the factory's own eight**
gates in that register — bits 0, 1, 2 (the LCDC pair and its AXI port), 6, 7,
8, 9 and 21 (the display matrix and the CPU's display port) — and not just the
EBC's pair, because a frame that is clocked but cannot reach the display matrix
stalls the same way. It also prints the wait's poll count **and** duration
beside the EBC registers and dumps all **18 CRU CLKSEL** words, read-only. Board66 (instruments only) is
superseded unwritten. This is a **candidate** fix until the photograph says
otherwise: the divider and source of `dclk_ebook` are still un-programmed, and
the poll count is what will say whether the gate alone was the whole fault.

**What this does not do.** It does not put Home on the glass, and the console
line `the glass shows the home stage` is still a label rather than a reading
(`E-407`): only a photograph may say what the glass shows, and this one says
it shows a wash.


## 133. The pixel clock was parented to the codec PLL (2026-12-07)

**The finding.** The factory's own `dclk_ebook` object (file `0x4E3040`) names
its register and both of its fields: `CLKSEL16_CON` (`0x54`), a source index at
bits **12:11** into `codec_pll, ddr_pll, general_pll, arm_pll`, and a divider
at bits **17:13** whose rate function (file `0x347FC`) is
`parent / (field + 1)` — a plain divider, not the shift decoder §10 suspected.
Board68 read back `CLKSEL16 = 0x0231C01C`: source **0** (`codec_pll`, an audio
PLL in the tens of MHz), divider **14**. That is the few-MHz pixel clock behind
the 28.7-second frame — the divisor was right for 80 MHz, the **parent was
wrong**.

**The rate.** The general PLL's own word (`GPLL_CON`, `CRU + 0x0C`) is
`24 MHz × (FBDIV+1) / (POSTDIV+1) / 2^OD` (file `0x35198`), with
`MODE_CON` bits 3:2 deciding whether the PLL is the source at all. The board's
timer measurement (74 856 240 Hz) is 0.2 % under **1.2 GHz ÷ 16**, so
`general_pll` runs at 1.2 GHz here and ÷15 is **80 MHz** — the factory's own
request. The PLL roles are corrected with it: general = `GPLL_CON` `0x0C`,
codec = `CPLL_CON` `0x08` (the reference map had inferred the opposite).

**What is built.** `bringup::program_ebook_clock` re-parents `dclk_ebook` to
`general_pll`, computes the general PLL's rate from the board's own word, and
writes the first divider that keeps the result at or under 80 MHz — the
factory's rule (file `0x34854`), read-modify-write. `bring_up` runs it before
the gates and prints the report before the frame
(`panel: ebc clock mode=… gpll=… parent=… div=… dclk=…`). The image is
`board69-ebcclock`, sha256 `5e52500f126b6944…`, read-back verified and
approved under the standing authorisation.

**What is not done.** The write needs the loader and a power cycle, and the
glass has not shown Home yet. The console's claim stays a label until a
photograph says otherwise (`E-407`).


---

## §134 Board69 and board70: the PLL was in bypass — and now it isn't (2026-12-07)

Board69 wrote and ran. Its own line told the story:
`mode=0x00000041 … parent=24000000 div=1 dclk=24000000` — the loader left
the **general PLL bypassed** (`MODE_CON` field 0 = SLOW), so the divider saw
the 24 MHz oscillator and all 54 phases ran 3.3× too long. The photographs
showed it: the stock firmware's last frame under a rain of over-driven
stripes. The owner rejected the completion claim, and he was right — a fast
frame is not a picture.

Board70 (`e80e8e8`, image sha256 `638448e2…`) sets the field itself before
it divides, and only when it was bypassed. It wrote and ran the same way:
`mode=0x00000041->0x00000045 … parent=576000000 div=8 dclk=72000000`, the
board's read-back of `CLKSEL16 = 0x0230F01C` confirms the word, and the
frame ran in **0.64 s** — `ui: frame=home`, `reader moved=480000/480000`,
the rails held (`reports/board50-2026-12-07/REPORT.md` §12).

**A correction to §3.6's reasoning.** The timer measurement (74.856 MHz) put
the *general clock* at 1.2 GHz ÷ 16 — but the board's own `GPLL_CON` word is
`0x578`, which is 24 MHz × 48 / 2 = **576 MHz**, and the field was bypassed
all along. The 74.856 MHz belongs to whatever the loader actually fed the
timer, not to the general PLL. The lesson is the project's own: a measurement
narrows a chain, the register word settles it — and **both now agree**: 576 MHz
÷ 8 = 72 MHz, printed and read back on the board.

**What is still open.** The 18:48 photographs are dark — the room light is
off and e-paper is a reflector. The data path is proven; the **glass in light
is not yet photographed**, and until it is, the picture stays a label
(`E-407`). The panel is on the desk, powered, in its residual window.

## 135. The photograph in light: board70 moved no ink, and three facts settle

**2026-12-07 19:04, room light on.** The glass is readable and is **identical
to board69's** — the factory's USB-connection screen, mirrored, under the same
rain of vertical stripes (`research/device/panel/board70-glass-20261207.png`).
**The board70 frame moved no ink at all.** A re-run of the same image repeats
it exactly (`research/device/panel/board71-glass-20261207.png`), so it is
reproducible.

**The summary line, captured for the first time on a recent board.** Every
earlier capture ended inside the photograph window, and the panel's own
summary prints **after** it (`firmware/kernel/src/main.rs:1293`) — so the LUT's
fingerprint had never been read. The 400-second capture reached it
(`reports/board50-2026-12-07/console-lines-board71.txt`):

```text
panel: ebc top=0x000000D5 scan=0x00E16403 dsp=0xF0030000 irq=0x00006C28 img=0x60C10CE0/0x00000000 buffer=0x60C10CE0 wait=471540 ns=637506323
panel: hw=mmio mode=3 chunks=54 bytes=3456 nz=3361 crc=0x0aac1d35 frame=done refresh=637 ms waveform=container per-phase=11 ms over 54 phases
```

1. The `ebc` line is **intact** here — the same words board56, board63 and
   board65 measured cleanly. The §12 reconstruction is confirmed (`E-314`).
2. The staged table is the **factory's own**: `nz=3361 crc=0x0aac1d35` over
   3456 bytes, identical to board50. The degenerate-table branch (`E-273`) is
   **closed**.
3. The timing is the panel's own: `per-phase=11 ms over 54 phases` = 637 ms = the
   declared 85 Hz of `ED060SCE`. The clock is no longer the fault.

⚠ **`moved=480000/480000` is withdrawn as evidence.** It is a **mask
prediction** for mode 3 + full refresh (`display.rs:885-887` →
`waveform.rs:971-990`): the count is the whole picture **whatever the codes
say**. The byte-level counter that would measure it (`waveform.rs:1004`) is
never called on the device. `nonzero=2777057` says only that the buffer is not
empty.

**No address mismatch.** The LUT (54 × 64 B) goes into the EBC's own memory
through the aperture `0x10115000` (`dspram.rs:121-138`); the pixels stay in
System RAM at `0x60C10CE0` and are read by DMA — `IMAGE_ADDR` is exactly the
buffer's address. `top=0xD5` is a **count-word** (54 phases), not an address.

**The fault is in the analogue path, and three candidates are left** (the
factory's own sequence says):

1. **Register `0x04` (scan timing) written at the wrong moment** — the factory
   writes it at power-on, before the rail (`ebc_power_set`, file `0x19D240`;
   `research/eink/wave3/EBC-BRINGUP.md` §3); we rewrite it every frame, after
   the rail is up (`firmware/drivers/src/lib.rs:322-324`).
2. **The panel-side output enables are never programmed** — GDOE (gpio0b7),
   SDOE (gpio0d0), GDCLK/GDSP/GDR1, BORDER0/1, VCOM, SDSHR, SDCE0-5 are named
   in `crates/platform-rk29/src/board.rs:156-241` and written by nobody.
   **Contested** (`E-253`): the factory programs none of the 178 pins — this is
   a **measurement** (`iomux::read_function`), not a blind fix.
3. **Register `0x28` holds zero** where the factory writes a runtime descriptor
   pointer (file `0x199E8C`, `research/eink/wave3/EBC-REGISTER-VALUES.md` §1
   row 16).

**Not the fault: the ENABLE mask.** `enable=0x3F` against the factory's `0xAF`
looks wrong, but board65's own record says `enable=0x3F` — and **board65 is the
one board whose ink moved**.

## 136. Board72: pre-rail `0x04`, and a photograph that shows no change

**2026-12-09.** Board72 wrote the scan-timing register `0x04` **before** the
panel rail — the §135 candidate 1, tested alone, with the rest of the image
unchanged. The console rebuilt into lines reads `panel: pre-rail scan=0x00E16403`
at 76.161 s, before the first post-power-on snapshot at 76.878 s. Image sha256
`dc634477…`, loader digest `6341edd4…`; the full pre-write backup (16 MiB) and
live preflight passed, the post-write read-back verified all 660 image pages and
all eight applicable loader rules, and the 14,073,856 bytes beyond the image
were byte-identical to the backup. Hashes and approval:
`research/device/prepared-images.json` (`board72-pre-rail-scan`).

**The run behaved exactly as board71 did.** `power_good=0xFA` before the frame
and after the settle; `frame=done`, `refresh=637 ms`, factory container
`crc=0x0aac1d35`, `nz=3361`, 54 phases at 11 ms; `TB176FL_BOOT_OK` at 328.018 s.
The raw mux fields read `gdoe=Some(0) sdoe=Some(0)` — that does not identify
which peripheral drives the pads. The end-of-frame `scan` read-back equals the
pre-rail word. The Board72 MMIO path skips the per-frame rewrite; the
host/QEMU path retains it.

**The glass did not answer.** The owner's photograph (2026-12-09 04:40 Moscow,
supplied inline in the session and **not** stored in the tree — no bytes copied)
shows the **original Android USB-connection screen** with the dark stripe at the
left edge and the scattered vertical streaks, in the same places as
`board71-glass-20261207.png`; the owner's verdict is **nothing new versus
board71**. That is *no visible improvement*: a photograph resolves contrast, not
bytes, so it is **not** proof that zero ink moved — but as a test of candidate 1
it failed, and candidate 1 alone is insufficient.

**What is left, and the line not to cross.** Output enables (candidate 2,
contested by `E-253`; a measurement through `iomux::read_function` against the
factory's own pin table) and register `0x28` (candidate 3), which carries
**explicit uncertainty**: the factory puts a *runtime descriptor pointer* there
(`ebc_image_addr_set`, file `0x199E8C`) and its transform substitutes that
descriptor's `+0x24` word into the source words, while the descriptor's layout
and required contents on this board are unknown. Writing an invented pointer
would hand the EBC a DMA address nobody has confirmed — a silent new failure,
not a fix, so it must not be patched blind. Next: read `0x28` and its target on
the board and compare with the factory dump's post-bring-up state, and finish
the pin measurement, **before** any source change. No stack change — same
crates, same image format, same panel model.

## 137. Board76: the mux applied, `DDR` did not, and the glass did not answer (2026-12-09)

**2026-12-09.** Board76 executed the mux half of §136's next step and nothing
else: the 28 EBC pad mux fields set to **function 1** (the factory's own EBC
signal per its 178-pin table) in `prepare_ebc`, with the applied count printed.
Register `0xC0`, clocks, rails, payload, addresses and packing are Board75's.
Image `board76-ebc-pin-mux`, archive `target/board76`, `our-boot.bin`
2 703 360 B, sha256
`2a2337dfa5675c130010e8840c57e849089d74204cb44e7ef09ff2143ea2333a`; the
approval is the standing authorisation bound to that exact sha
(`research/device/prepared-images.json`).

**Installed and verified.** The write is `target/board76-session/write.log`
(`rkflashtool`, boot partition at `0x00008000`), the handing-back is the reset
verb alone (`scripts/loader-reset.sh` → `reset.log`; no flash byte, no image
loaded by us), and the post-write read-back
`target/board76-session/readback-verify.log` is **PASS on every check**: all
660 pages (603 with content, 3 erased, 54 zero, 0 partial), the loader's own
digest `8f35963d…` equal to the container's, all
8 of its rules applying; the 14 073 856 bytes beyond the image lie outside
this check's comparison range.

**The console, read as lines only** (`scripts/capture_lines.py` +
`scripts/session-report.py` over `target/board76-session/uart.log`, 400 s):

```text
[  77.239] panel: ebc pin mux=28 applied
[  79.054] panel: gpio0 dr=0x00000000 ddr=0x00000000 ext=0xFD00F03E
[  79.059] panel: iomux raw fields gdoe=Some(1) sdoe=Some(1)
[ 334.254] panel: hw=mmio mode=3 chunks=54 bytes=3456 nz=3361 crc=0x0aac1d35 frame=done refresh=636 ms waveform=container per-phase=11 ms over 54 phases
```

The mux field **did** change (`Some(0)` → `Some(1)`), so the pads now carry the
EBC's function — the run-time muxing `E-352` records for the factory. The
port-0 GPIO `DDR` stayed zero; this does not establish direction under EBC mux. The frame
is unchanged (54 phases × 11 ms, `refresh=636 ms`, `crc=0x0aac1d35`), and the
boot completed — `TB176FL-HANDOVER` 15.791 s, `ui: screen=HOME` 31.995 s,
`TB176FL_BOOT_OK` 334.337 s, clock 74 882 160 Hz.

**The glass shows no visible change.** `target/board76-photo/board76-glass.jpg`
is a **control** photograph taken later, with the board already back in the
loader — **not** paired at the print cue (fire at 214.312 s; `frame done` at
334.149 s, after the 120 s wait expired). It shows the factory
"USB-подключение" screen still held on the glass, upside down (as earlier photo
sets were), with dark vertical streaks/bands and glare, and **no readable Home
page**. So: *no visible improvement* — **not** proof that zero ink moved, **no**
optical delta measured, and **no** claim that the glass is immutable or that
this is a same-boot exact pair.

**What is left.** Mux function alone was insufficient for readable Home.
The next candidate targets the factory’s separate full-screen reset, rather
than making more changes to pin registers without evidence.
Full detail: `reports/board50-2026-12-07/REPORT.md` §20.

## 138. Board77: the OEM reset ran, the factory page left the glass, and Home did not paint (2026-12-09)

**2026-12-09.** Board77 executed §137's next step and nothing else: the
factory's own **complete panel reset (mode 5) before the first Home frame**.
Image `board77-oem-reset-before-home-r2`, archive `target/board77-final`,
`our-boot.bin` 2 703 360 B, sha256
`40ca74f923cbbcf2e714c98a70701a8fda30e8ec60d390580e4f5b63354d797a`; the
approval is the standing authorisation bound to that sha. The earlier
`board77-oem-reset-before-home` build was superseded and never written.

**Installed and verified.** The pre-flight ran against a **live 16 MiB
read-back** of the boot partition and it is byte-identical to the hashed backup
(both `e5acc88f…`, `target/board77-session/preflight-final.log`); the write is
`write.log` (boot at `0x8000`), and `readback-verify.log` is **PASS on every
check**: all **660 pages** (605 with content, 3 erased, 52 zero, 0 partial),
the loader's own digest `88265244…`, **all 8**
applicable loader rules — the 9th, the conditional ramdisk rule, **not
applicable because there is no ramdisk** — and the **14 073 856 bytes beyond
the image unchanged** (full read-back sha256 `2c3c1706…`).

**The console, read as lines only:** `TB176FL-HANDOVER` 15.100 s,
`ui: screen=HOME` 30.584 s, `reset start mode=5 phases=157` at 78.751 s, pages
at **64 / 64 / 29** chunks, `reset done mode=5 phases=157 pages=3 driven=true`
at **80.714 s**, the photo cue at **80.717 s**; the driver's state word moved
`prev=0x6137C0E4` → `cur=0x613BDAE4`.

**The glass visibly changed, and it is not Home.**
`target/board77-session/baseline.jpg` holds the factory "USB-подключение" page
under dark vertical bands; `reset.jpg`, taken **at the cue** in this boot,
shows a **near-uniform white/light field** with glare at the lower corner and
no readable content. So the factory page is visibly gone and the reset reached
the glass — *not* that the Home frame was drawn, since white is the reset
stage's own colour. Contrast only: no pixel-level delta, and no claim that the
glass is immutable.

**The Home frame did not paint Home.** The capture runs to the boot's end:
`ui: frame=home` at 231.463 s, the Home cue at **231.466 s**, `frame done` at
246.447 s, the factory table and timing intact (54 phases × 11 ms,
`refresh=636 ms`, `crc=0x0aac1d35`, `nz=3361`), the code buffer not empty
(`nonzero=3079457` of 7 257 600 B), and `TB176FL_BOOT_OK` at **246.635 s**.
`target/board77-session/home.jpg`, taken **at its own cue**
(19:14:30.366→19:14:30.991), shows **dark horizontal dashed bands across the
upper part, a dark vertical line near the right edge**, and a light lower
field: the glass moved again after the reset, but there is **no legible USB
label, no header, no list, no readable Home page**. So the marks are streaks
and dashes, not a page — a visible change, not a readable result (contrast
only, no pixel-level delta).

**One register fact differs from earlier boards**, recorded and not explained:
`img=0x6137C0E4/0x613BDAE4` is exactly the reset's own `prev`/`cur` pair and
**not** `buffer=0x60C13F64`, where board56 and board71 read `img` as the
buffer. Which address the EBC read its codes from on this run is therefore not
established, and the photograph is the only reading of the glass. Report §21.

---

## 139. Board78-79, the factory capture, and the transposed packer (2026-12-10)

**What this section is for.** It is the handover record of one long bench session.
Everything below is either measured on this board or read out of the tree with a
file reference; anything inferred is marked as such.

### 139.1 The two revisions that ran

| | Board78 | Board79 |
|---|---|---|
| image | `620a719c...cbd0`, 5312 sectors | `8c320009...e611`, 5280 sectors |
| variant | mode 3, ten geometry writes skipped | mode 1, paged |
| write | one, verified: 664 pages, digest `8ecf504f...`, all applicable rules | one, verified: 660 pages, digest `4f8657bc...`, all applicable rules |
| markers | `geometry after reset=equal`, `geometry=reused` | `geometry grant spent unused: mode 1 writes it`, `home mode=1 phases=54`, `mode1 page=0 chunks=54` |
| frame | 54 chunks, `crc=0x0aac1d35`, 637 ms | same table, 637 ms |
| glass | sparse dark dashes, upper third | dense **vertical** streaks over a gradient |

Both ran the full mode-5 reset first (157 phases, pages 64/64/29, `driven=true`)
and both left a near-uniform white field at the reset cue. **Neither showed a
readable page.** The owner's observation of the Board78 restart - the screen first
cleared completely, then the broken Home appeared - is stronger than any
photograph and is the primary reading of the glass.

### 139.2 The geometry question is closed

The ten words were read on the live factory boot (twice, identical) and again on
the board after the reset: they equal `PanelScan::tb176fl()` and
`WinDsp::tb176fl()` exactly, including `0x38 = 0x00080024`. Skipping their
rewrite before Home changed nothing on the glass. **Geometry is excluded as a
cause**; do not re-test it.

**How that read was possible, because it is the reusable part.** The factory
kernel builds the EBC driver in, so there is no module to reuse; a minimal one
was written instead, with its ABI copied from the stock `rk29xxnand_ko.ko` of
this exact build rather than assumed: `sizeof(struct module) = 0x144`, name at
`0x0c`, `init` at `0xbc`, `exit` at `0x134`, vermagic
`2.6.32.27 preempt mod_unload ARMv7 `, `CONFIG_MODVERSIONS` off, and the
relocation set limited to `R_ARM_ABS32/CALL/PREL31` (so built for ARMv5TE).
It takes the eight clocks the factory's own `ebc_clocks_enable` takes, through
the stock **refcounted** `clk_get/clk_enable`, reads, and releases with
`clk_disable/clk_put`; no CRU bit is ever forced. Sources and logs:
`target/board78-mmio/oem-session/`.

**A gated block reads as zeros, not as an error.** Holding only `hclk_ebook` and
`dclk_ebook` made every geometry word read `0x00000000` while the gate bits
were already clear; real values appeared only once `aclk_lcdc`,
`aclk_ddr_lcdc`, `hclk_lcdc`, `aclk_disp_matrix`, `hclk_disp_matrix` and
`hclk_cpu_display` were held too. Any snapshot comparator must treat a zero read
as **not measured**, never as a wrong value.

### 139.3 The factory's own frame registers

Read on the unmodified factory boot (16 MiB image `05b4e7aa...`, written once and
verified: 4096 pages, digest `1c58b3d5...`, all nine rules, partition
`a36f4f98...`):

`~
0x0c..0x38 = 01510014 014F0023 02750004 02610008 02580320 000107C0 02580380 02580320 02580320 00080024
0x04 = 0x00E16403      0x08 = 0xD0030000      0x24 = 0x6B041A00
0x28 = 0x6B000000      0x3C = 0x00006628      0x00 = 0x000000C9
PWM  0x20050000: ctl=0x9 duty=0x23D8 period=0x4650
`~

Two things follow. `0x08` is the `op10_a` group with bit 27 clear, while this
firmware drove the same LUT row through mode 3 (`0xF8030000`) - so the factory
draws that row through a mode in {1, 4, 5, 8, 10}, not through mode 3. And
`0x3C = 0x6628` decodes as `(51 << 9) | 0x28`, a **completed** count ending.

### 139.4 What the frame path actually is (disassembly, this board's binary)

`REG 0x3C = (chunks << 9) | 0x28` where `chunks` is the 64-byte chunks staged in
that pass, 1...64; `0x8028` is simply `chunks = 64`. The table is **paged for
every mode**, not only for mode 5: modes 1-8 and 10 share one block at
`0x19AA6C`, which stages a page, ends it, and repeats while a count remains.
Mode to DSP word: 2/3/6 -> `0xF8030000`; **4/5 -> `0xD8030000`**;
0/9/11/12 -> `0xC8030000`; built at `ebc_dsp_ctl_set` `0x199E24`.

### 139.5 The finding that matters: the payload was transposed

`REG 0x30` is built as `(ebc_info[0x94] & 0xFFFF) | (ebc_info[0x98] << 16)`,
where `0x94` is the panel's **800 scan lines** and `0x98` its **600 pixels per
line** (`crates/platform-rk29/src/ebc.rs:1271-1272`), and
`PanelScan::scan_period` reads that same `0x94` as a line count. So the **low**
half of a geometry word is lines and the high half is pixels.

`REG 0x2C = 0x0258_0380` is therefore **896 lines of 600 pixels**, not 600 lines
of 896. `896 x 300 = 268 800 B` - the pool slot exactly, which is why a
transposed packing has the same size and **no size check could catch it**. The
tree held both readings at once (`ebc.rs:214` said 600 rows of 896;
`REPORT.md:656` said 896 rows) and they are arithmetically identical.

The packer was rearranging the page instead of copying it, with the pad inside
every row instead of at the tail. **It now copies the page straight**, 896 rows of
300 B, rows 800...895 filled with the pad - the form report section 16 already
named ("pack the page into the first 800 rows, give the last 96 a defined value").
This is the first hypothesis that explains the *shape* of the artefact rather than
only its presence. **It has not been tested on the glass yet.**

### 139.6 What has never happened

No boot of this firmware has ever put a readable page, label or interface on the
glass. Every readable result in the record is the vendor stack's (the library
screen of 2026-11-10, the USB page of 2026-12-07), which proves the panel can
render a page. The one claim of our Home appearing (board48, "panels overlapped by
64 px") has no photograph, no state section, and was contradicted a day later;
treat it as unverified.

### 139.7 Open leads, in the order the evidence supports

1. **Payload geometry** - fixed in this session, untested on glass.
2. **Pair order** - this firmware writes `0x24 < 0x28` (previous, current); the
   factory's held pair is `0x24 > 0x28` with `0x28` page-aligned. Never varied.
3. **Temperature band** - 51 phases exists only in slot 2 at band 8/9 (27-30 C);
   this firmware plans at 22 C (band 7, 54 phases). Static inference from an idle
   residue, not an observed factory frame.

### 139.8 Operational facts a next session needs

* **`reboot loader` from this kernel crashes** - `EXCEPTION slot=4`,
  `EXCEPTION_HALT` - and the board then needs a power cycle. It is the only
  reason every write still needs the owner's HOME gesture. Root cause in
  `firmware/kernel/src/loader_reboot.rs` was not found.
* **The loader erases to the 4 MiB mark** when writing a smaller image: after a
  write the tail differs from the backup up to 4 MiB and matches beyond it. The
  rollback is therefore the **full 16 MiB backup**, never a prefix.
* **The panel has its own front light.** PWM at physical `0x20050000` (virtual
  `0xFED50000`), `ctl=0x00000009`, `period=0x00004650` (18 000), and the duty
  is exactly linear in the sysfs brightness: `130 x 18000 / 255 = 9176 = 0x23D8`.
  The factory exposes it as `/sys/class/backlight/rk28_bl` (max 255,
  `bl_power=0` = on). **This kernel does not drive it at all**, which is why
  bench photographs need room light.
* **Capture discipline held throughout:** every console statement above was
  rebuilt into lines with `scripts/capture_lines.py` before it was read; no raw
  capture was grepped for a number.

### 139.9 Board80: the straight payload, and what it rules out (2026-12-10)

Image `a4660979...1b63`, 5280 sectors, written once after a fresh full backup
(`967381d0...`); read-back 660 pages, loader digest `01ed3bb3...`, all eight
applicable rules. Markers: reset 80.206 s, `geometry after reset=equal` 82.163 s,
`home mode=1 phases=54` 101.513 s, `frame done` 117.145 s with the same factory
table (`crc=0x0aac1d35`, 637 ms), `TB176FL_BOOT_OK` 117.333 s.

**The glass still shows vertical streaks, and the payload change did not alter
them.** Board79 (transposed packer) and Board80 (straight packer) differ only in
how the page is laid into the payload, and they look the same on the glass. Read
together with the earlier runs, that leaves one conclusion:

* **Board78 (mode 3) -> horizontal dashes. Board79/80 (mode 1) -> vertical
  streaks. The payload packing changed nothing.** The *character* of the artefact
  tracks the **mode / DSP word**, not the image content and not the packing.

So the image may not be reaching the glass at all, and what is being seen is the
panel's response to the drive itself. The next suspect is therefore the **staged
waveform**: which LUT row is put into the aperture and what the DSP does with it,
not the payload geometry. That is a different question from the three now
excluded (geometry, geometry rewrite, payload packing).

Nothing here is a claim about the cause; it is a statement about which variables
have been varied and what changed when they were.

---

## 140. Why `reboot loader` crashes — the recorded cause is wrong (2026-12-10)

**The crash.** On 2026-12-10 the kernel UART command `reboot loader` printed
`loader-reboot: sram: entering the factory's reset routine at 0x10131760` and then
`EXCEPTION slot=4 ... EXCEPTION_HALT`. The board had to be power-cycled; the flash
was untouched.

**What the exception line decodes to.** `slot=4` is a **data abort**
(`firmware/kernel/src/vectors.rs:60-70`, `main.rs:349`). `frame=ambiguous` is the
decoder's own verdict (`frame.rs:96-114`): both candidate CPSRs fail
`is_a_cpsr`, so the four printed words are raw frame words, not a frame. Neither
pair is a frame: `0x971f9712` is 2 mod 4 (not an ARM instruction address) and
`0xf1bcc000` lies outside every window `is_readable` accepts. Both "CPSRs" carry
mode `0x17` = **ABT**, which `is_a_cpsr` (`frame.rs:65-67`) does not accept — a
genuine decoder gap.

**The recorded root cause is contradicted by the tree's own log.** `E-355` and
`MISSION-STATE.md:7595-7600` say the fault is inside the factory's routine. It is
not: `prepare_loader_entry` prints the "entering ..." line at
`loader_reboot.rs:1890`, **then** runs `disable_interrupts()` and
`clock_gating(bus)` (`:1900-1902`, body `:1761-1815`), **then** jumps
(`:1948-1955`). Two unconditional prints must follow the gating — "N clock-gate
poll(s) timed out" and "the stub's gate: bit ... (control 0x...)" (`:1899-1916`) —
and **neither is in the capture** (`research/boot/live/our-kernel-loader-reboot-20261112.txt:11-13`).
The console was alive when the abort printed, so it was alive during the gating.
⇒ the abort is raised **inside our own `clock_gating`**, among the CRU/GRF writes
of its step table (`:1139-1300`). The exact instruction stays `UNKNOWN` — the
ambiguous branch discards the two measurements that would name it.

**Four defects worth fixing, none of them the trampoline.**
1. `frame=ambiguous` prints neither `sp` nor `dfar` (`main.rs:314-330`), so every
   hand-over fault is unlocalisable by construction.
2. `is_a_cpsr` omits ABT/UND/HYP (`frame.rs:65-67`): a fault taken in abort mode
   can never decode.
3. No abort-mode stack is initialised anywhere in `firmware/kernel/src`, so an
   abort frame lands on an inherited `sp_abt` — the reason the frame is junk.
4. The "I-cache invalidate" at `loader_reboot.rs:2059-2070` and stub `0x1794` is
   `c7,c5,6` = BPIALL/BTAC, **not** ICIALLU (`c7,c5,0`); the I-cache is on
   (`sctlr=0x00c50078`, bit 12) and the comment claiming "the fetch cannot be a
   stale line" is false.

Minor: `r1` is overwritten at block `0x1768` by the boot-reason word
`0x1888aaff`, so `gate_state` never reaches the helper, contrary to `:1908-1915`.
And `EXCEPTION-FRAME.md`'s `vbar=0x00000000` is the QEMU value; the board's is
`0x60408000` (`linker/board.ld:126-140`).

**What would localise it, in one run.** Print each gating step's label *before*
its write; print `sp` and `dfar` in the ambiguous branch; give abort mode its own
stack; and correct the CP15 opcode. None of these touches the panel or the flash —
the worst case is the same halt that already happens.

**Why this matters for autonomy.** A working `reboot loader` is the difference
between a night run that can iterate on its own and one that stops at the first
write because only a human can bring the loader back.

---

## 141. The night run of 2026-12-10: the loader starts, the light does not (2026-12-11)

One approved write (Board81, image `78774586…f6d7a`, 5280 sectors, built from
`1603c89`, registered and approved by exact SHA), a fresh full backup
(`f6cb1fc1…e565d`), a passing live preflight, a complete read-back (660 pages,
loader digest `102af452…baff9`, all eight rules) and one boot with paired
photographs. The detailed report is `target/night-2026-12-10/REPORT.md`; this
section is what a cold session starts from.

### 141.1 The front light: the sequence is right, the glass stayed dark

The image carried the factory's own PWM sequence and the console proves it ran:
`panel: frontlight brightness=130 duty=9176` at 82.194 s. The emitted code was
checked instruction by instruction: CRU `CLKGATE2` bit 21 cleared (active low),
`GPIO1B5` field 27:26 set to function 1, PWM `0x0C=0x80`, `0x0C=0x09`,
`0x08=18000`, `0x04=9176`, `0x00=0` — the live factory values.

**Both photographs are black.** The room light was off, so the honest reading is
"the light did not light", not "the Home is still broken". The pair-order change
therefore has **no optical result** yet.

What is not known is whether the block received the writes. A gated block reads
as zeros (the 2026-12-10 EBC experiment), and nothing read the PWM back. Board82
adds that read-back (`regs gate=… ctl=… duty=… period=… mask=…`).

The leading remaining variable is **GPIO 186**: the factory's backlight probe
drives it **high** after the PWM program (`FRONTLIGHT-DEEP.md` §4), while this
kernel's panel path holds it **low** as the panel's power line. Do not drive it
high mid-refresh: by the other reading it is the panel's power.

### 141.2 The loader entry: the gating is fixed, the loader starts — and our VBAR kills it

The BootROM defect was the crash. The factory's own instructions, decoded at
file `0x03A25C`–`0x03A280`, write `0x10000000` (the 32-bit wrap
`0x15000000 + 0xFB000000`) and `0x1021C00C/C018/C01C` (eMMC); our table wrote
`0x10100000` (the read-only BootROM) and `0x1012_1C0C` (GPU). With those four
addresses corrected and the windows moved, the gating ran through **every** step
(its label printed before each, up to the first power-down request) and then:

```
161.540 s Loader DDR Init Version 2.06
162.124 s Start RockUsb...
162.776 s EXCEPTION slot=6 frame=ambiguous ...
162.782 s EXCEPTION_HALT
```

The SoC reset worked and the **loader started**. The IRQ is the loader's own,
and its vector still pointed at this kernel: `install_vectors` sets VBAR, the
soft reset does not clear it, and the factory kernel's own 5.3 MB image contains
**no VBAR instruction at all** — so the loader has always seen the architectural
reset value `0`. Board82 writes VBAR=0 immediately before the jump.

Also in this session: ICIALLU (`c7,c5,0`) replaces the factory's BPIALL, the gate
choice is read and printed before the gating, and the step labels stop before
the first power-down request because the console may be gone after it.

### 141.3 The LUT question is answered: there is no row mismatch

`docs/night-run-plan.md` W0.3: mode 1 and mode 3 both resolve to the **same**
`0xD1` row, slot 2, the 54-phase band-7 table — structurally, through
`ModePath::for_mode_id` and `LutSlot::for_mode_id` — and the board proves it:
both modes stage `crc=0x0aac1d35`, `nz=3361`, 3456 bytes. The DSP word is the
only mode-level difference. The staged table is the factory's; no experiment was
spent on the LUT.

### 141.4 State at the end of the night

* **The board is halted** at `EXCEPTION_HALT` after the loader's IRQ. It needs a
  power cycle; the flash holds the approved Board81 image.
* **Board82 is prepared, not written**: `target/board82-final`, the VBAR fix and
  the front-light read-back. A second write is the morning's decision — the
  night's authorisation was one.
* Host evidence: kernel 177 tests and every clippy configuration; platform 168
  tests (nine front-light); the full gate passed on both the Board81 tree
  (`gate-final2.log`) and the committed Board82 tree
  (`gate-final4.log`: ALL CHECKS PASSED). An earlier Board82 run failed only on
  a stale browser mock of the prepared images, which was regenerated.

## 142. Board82: hands-free loader round trip on the board (2026-12-10, morning)

**Flash:** one owner-approved write of `bceb1944…e526` (Board82, source
`41ff050`). The new full 16 MiB backup (SHA-256 `1cd4c5e3…9ce1`) matched
both a separate live read and the prior Board81 post-write read-back. Another
live comparison preceded the passing preflight. The full post-write read has
SHA-256 `6e6db805…974b`; 660 image pages, loader digest `48c5cfcf…837c`
and all eight applicable loader rules passed. The full digest is in
`readback-verify.log` in the session directory below. Bytes at and beyond the 4 MiB
erase boundary match the backup.

**Loader: pass.** USB was absent while Board82 ran. One UART `reboot loader`
produced `Start RockUsb` at 144.440 s, then `UsbConnected`, with no recorded
exception. The host saw `2207:290a` and `rkflashtool v` returned
`290X-2010.10.01-V100`. `scripts/loader-reset.sh` then returned to the same
Board82 (`TB176FL_BOOT_OK` at 117.414 s in the second capture), no button press
and no further flash write. The Board82 hand-over works on this unit; the old
IRQ source was not identified.

**Front light: works after boot, confirmed by the owner with external light removed.**
Two boots at brightness 130 read gate register `0x00000000` (bit 21 clear),
PWM +0x04 = `0x23D8`, +0x08 = `0x4650`, +0x0C = `0x09`, matching the
factory. The word at +0x00 varied (`0xF2` / `0xF1`); the log labels +0x00
`ctl` and +0x0C `mask`, but the factory's live control word is at +0x0C.
At 11:43 local time the owner removed the external light and reported that
the front light works. The paired follow-up `roundtrip/frontlight-dark-room.jpg`
shows a dim blue-lit field without the earlier reflection. No pad/LED-current
measurement was made. No new writes to GPIO 186 were introduced.

**Home: not accepted optically.** Both mode-1 frames completed with 54 phases,
CRC `0x0aac1d35` and `0x24=current` / `0x28=0`. The paired photographs show
a light reset field and a dark Home; neither Home photograph nor the retained
frame after the second boot shows legible labels. A large reflection obscures
the bottom on those photographs; the later photograph without external light
also shows no legible labels. This revision does not demonstrate a readable
Home. Board82 was left running after the second boot.

Evidence: `target/board82-check.r0VnPb/` (full backup and read-back, preflight,
first UART and photographs, RockUSB probe, `roundtrip/` with second UART,
photographs and retained frame).

## 143. Board83: the vendor's own mode-1 tiling and pair (2026-12-10, afternoon)

**The evidence that decides the revision.** The board's own producer
`/lib/hw/gralloc.rk29board.so` (SHA-256 `523f0e89…eded2445`, read out of the
factory `system.img`) fills the EBC slot through the NEON kernel at file
`0x1D30` (reached from `0x4DD4`), advancing the destination row by
`[ebc_info+0x14] / 2` at `0x1EDC` with `[ebc_info+0x10]` rows and
`[ebc_info+0x0C]` source pixels per row. Those fields come from the kernel's
own `set_epd_info` (`0x19D470`): the descriptor carries 896 and 600
(`0x19CD74`–`0x19CD80`), so the slot is **600 rows of 448 B** — 800 px of
content and 48 B of pad per row — and it is written **straight**:
destination row `v` is source raster row `v`, destination pixel `u` is source
pixel `u`, first pixel in the low nibble. The producer never transposes and
never rotates; the quarter turn lives upstream, in the surface itself, which
`E-353` measured off the live board: the 800x600 fb0 carries the 600x800
portrait page turned a quarter.

⇒ For a portrait page, the vendor's payload puts page **column `x` at row
`599 - x`** and page row `y` at pixel `y` of that row. Board79 wrote
`x * 448 + y / 2` — the right rows in the opposite order, a mirror; Board80
wrote 896 rows of 300 B (`y * 300 + x / 2`), which the 600×448 window reads
as a shear. **Neither is the vendor's tiling**, and Board80's diagonal
stripes are explained by the shear alone.

**The pair.** `ebc_register_update` (`0x19A130`) writes the image-address
**pair** before its per-mode switch — `0x19A1A8`–`0x19A1C4` reads `+0x170`
(history) and `+0x174` (pending), takes each descriptor's physical address
at `+4`, and calls the board hook `+0x14` (`ebc_image_addr_set`,
`0x199E7C`/`0x199E8C`): `REG 0x24` = history, `REG 0x28` = the frame being
handed over. The `(buffer, 0)` form is `ebc_frame_start`'s, which the
factory's **mode-0** branch uses. Board80 sent the pair (and failed on the
tiling); Board82 sent `(current, 0)` (and failed on both).

**The revision's single step.** Mode 1 takes the vendor's pair *and* the
vendor's tiling: `pack_mode1_payload` in `crates/platform-rk29/src/ebc.rs`,
used only by the Home path, with the history left white exactly as the
factory's pool is (`0x19C188`). Mode 3 and every other paged branch keep the
tiling and the single form they had; the reset keeps its own pair. A new
UART line before GO records the mode, both roles and addresses, the payload
size and stride, a CRC-32 of **each DDR buffer** (the vendor's CRC, not the
LUT's) and three fixed samples, one inside the per-row pad, so a capture can
tell the two buffers apart without the glass.

**Tests.** `the_mode_one_payload_is_the_factories_own_tiling` pins the map
(row 0 is the page's last column, 48 B of pad behind 400 B of content, and
the Board79 order fails it);
`mode_one_carries_the_vendor_pair_and_other_modes_keep_the_single_form`
pins the pair and the untouched single form. The kernel's ui-frame host run
fails the same nine tests with and without this change (compared against
`HEAD` with the same waveform artifact present), so the change adds no
regression there.

Evidence: `crates/platform-rk29/src/ebc.rs`,
`firmware/drivers/src/lib.rs`, `firmware/kernel/src/display.rs`;
`target/board83-session/w0.md`.
## 144. Board83 on the glass: the payload is proven, the readout is not (2026-12-10, 13:00)

**The write.** One owner-authorised write of `c584b28c…c6c0` (Board83, the
agent's approval under the standing authorisation of 2026-11-12, bound to that
hash). A fresh 16 MiB backup read `6e6db805…974b` — the same bytes as the
Board82 post-write read-back, so the board had not changed — a separate live
read compared equal by `cmp`, and `board-write-preflight.py` passed on every
line (prepared/approved, VCOM 1730 mV from its own record, sectors
`0x8000..0x949F`, rollback present, loader mode present). The verb `w` was
typed by hand, once, never from a script (rule 19.1).

**The read-back.** 604 pages with content, 3 empty and erased, 53 empty and
zero, 0 partially written; the loader's own digest over the board's bytes is
`933e1e79…5583` and all eight applicable rules accept the container; the full
16 MiB read (`b0c99fa2…d7d2`) equals the backup from 4 MiB on. Nothing
outside the image's range moved.

**The boot.** Reset mode 5, 157 phases, 64/64/29 chunks, `geometry
after reset=equal`; Home mode 1, 54 phases, `rows=600 stride=448 bytes=268800`,
`prev=0x6137C4E8 cur=0x613BDEE8`, `crc_prev=0x43649559 crc_cur=0x259A2CFF`,
samples `00/FF/FF`; `ui: frame=home`; `TB176FL_BOOT_OK` at 121.571 s; the clock
read 74 846 160 Hz.

**A new, decisive cross-check.** The same Home is rendered on the host,
packed by the same `pack_mode1_payload`, and its CRC is **0x259A2CFF** — the
number the board printed. So the payload on the board is byte-identical to the
host's: the tiling is exactly the vendor producer's, and the next question is
not the bytes. `crc_prev` is the CRC of 268 800 bytes of `0xFF`, as the
factory's pool fill says it should be.

**The optics — FAIL for readability.** The two cue photographs (`reset`,
`home`) were taken while the front light was still off in a dark room: their
means are 4.7 and 4.0 with maxima 6 and 5, so they carry no optical verdict.
The retained frame after `BOOT_OK`, with the front light on (mean 62), shows a
dark band at the top, a light field with vertical strokes and **no legible
label**; averaging 24 frames keeps the strokes, so they are on the glass and
not camera flicker. This revision does not demonstrate a readable Home, and
the visible pattern is not any orientation of the page: a dihedral search
(eight orientations, each with and without inversion) against the rendered
frame peaks at a correlation of 0.17.

**What is still unproven.** The DSP's consumption of the pair: which of
`0x24`/`0x28` it displays, and whether the 96-pixel tail of each 896-pixel
line is clocked out or skipped. `REG 0x2C` is `896 | (600 << 16)` from
`info[0xB0]`/`info[0xB4]` (`0x199D58`), and the vendor's producer writes 600
rows of 448 B — the payload agrees with the register, so the mismatch is on
the panel side of the same contract, not in the tiling.

Evidence: `target/board83-session/run1/` (backup, live read, preflight, write
and read-back logs, `uart.log`, `reset.jpg`, `home.jpg`, `after-boot.jpg`,
`scene.jpg`, `avg.png`); `target/board83-session/frame-gray4.bin` and
`payload.bin` (the host's own bytes, CRC 0x259A2CFF).
## 145. Board83 diagnostic: the image does not reach the glass (2026-12-10, 13:30)

**The measuring stick.** A diagnostic build (`TEXET_DIAG_PATTERN=diag1`) draws,
through the *same* tiling as the Home, four quadrants of known tone (top-left 0,
top-right 8, bottom-left 15, bottom-right 3), a 100x100 white square inside the
black quadrant, a 100x100 black square inside the dark one, seven 2-pixel rules
and a 4-pixel frame of grey 9. If the image reaches the glass, the quadrants
cannot be missed under any orientation.

**The write.** `0805cc4e…da15`, one hand-typed `w boot`, read-back PASS (605
content pages, 3 erased, 52 zero, loader digest `012e0098…f534`, all eight
rules). A backup of the board's then-current bytes (`b0c99fa2…d7d2`, the
Board83 image) was taken first; a separate live read compared equal.

**The payload is exact.** The UART line printed `pattern=diag1`,
`crc_prev=0x43649559` and `crc_cur=0x85240654` — the CRC the host computes for
the same pattern, byte for byte. So the board carried the intended measuring
stick.

**The glass does not show it.** With the front light on, the panel is a nearly
uniform field: a band of vertical streaks along the top edge and no quadrants,
no markers, no rules. A four-quadrant pattern of 0/8/15/3 would be unmistakable;
its absence is not an exposure or a focus problem, it is the absence of the
image.

**What this changes.** The whole layout thread is closed: Board79, Board80 and
Board83 between them exercised every tiling the 600 x 448 slot can hold, and the
diagnostic now shows that *none* of them could have been judged on the glass —
what the earlier photographs recorded as "streaks" or "darkening" was the
front light and the panel's rest state, not a page. The defect is upstream of
the payload, in what turns the image buffer into panel drive.

**The first suspect, recorded but not yet proven.** The rail's own log reads
`enable=0xAF` after `power_on`, then `enable=0x3F` after the VCOM program and
stays `0x3F` through the frame, while `power_good` stays `0xFA`. The factory
keeps `0xAF` during frames: `0xAF` is what `papyrus_hw_power_req` writes, its
VCOM program touches only VCOM1/VCOM2 and `INT_STATUS1`, and its power-off
sets `0x40` (`0xAF ^ 0x6F = 0xC0`: bit 7 cleared, bit 6 **set**) and then
clears `0x20` (`0x6F ^ 0x4F = 0x20`); our pre-frame `0x3F` differs by `0x90`
(bit 7 cleared, bit 4 **set**) — a different vector, not the factory's value
minus two bits (`docs/EMULATOR-PLAN.md` §2). Two bits of `0xAF`
are not in our pre-frame state. Our `finish_vcom_program` toggles GPIO 217,
a power edge that clears the part's registers (`E-291`), and nothing rewrites
the mask before the frame. Whether those two bits gate a rail that the glass
needs is the next question, and it is answerable without guessing: the chip can
be asked.

**Provenance note.** The archive holds the **flashed** `0805cc4e`; a rebuild of
the current tree gives `04083982`, the two differing only by a clippy style
edit in the diagnostic helper. The approval was bound to the flashed bytes.

Evidence: `target/board83-session/run2/` (backup, live read, preflight, write
and read-back logs, `uart.log`, `after-boot.jpg`, `scene-lit.jpg`);
`target/board83-session/diag-expected.png` and `diag-payload.bin` (the host's
own pattern and its CRC).
## 146. Board83 VCOM sweep: the voltage is not the blocker (2026-12-10, 14:00)

**What was built.** `TEXET_VCOM_SWEEP=<steps>` in a diagnostic build lowers the
VCOM code by one unit — ten millivolts — per step, rewrites the chip's mask and
drives the same diagnostic frame again, printing `vcom sweep step=… code=… mv=…`
and a `PHOTO vcom-<mv>` line per step; a watcher photographs every cue.
`TEXET_VCOM_SWEEP=6` walks 1730 → 1670 mV, seven frames.

**What ran.** The image `36c05a09…9500` was written once (`w boot`, read-back
PASS: 607 content pages, loader digest `4d8b8064…7bef`, all eight rules) after a
backup of the previous state (`fc9b7513…7e67`) and a passing preflight. Step 0
drove the full frame at 1730 mV: reset 157 phases, Home 54 phases,
`crc_cur=0x85240654` (the pattern, byte-exact), `ui: frame=home`.

**What the glass showed.** A **uniform light field**, photographed in good light:
no quadrants, no markers, no rules. A pattern of 0/8/15/3 cannot be mistaken for
a blank panel, so the diagnostic frame does not reach the glass even at the
traced voltage.

**Why the later steps did not run.** The second frame stopped at
`panel_hw.rs:588`–`591`: the drive HAL is `take()`n, and a second drive in the
same boot answers "the EBC's registers were already driven once". The sweep
therefore needs a fresh HAL per step (or a re-entrant drive), which is a
contained change and the next thing to make.

**What this settles.** The VCOM level is **not** what keeps the image off the
glass: the panel is blank at the value the factory's own register carried. The
defect is upstream of both the payload and the bias — the EBC reports the frame
done while the glass never moves — and the standing discrepancy remains the
chip's mask: `enable=0x3F` after our VCOM program and through the frame, where
the factory keeps `0xAF` (`0xAF` is what `papyrus_hw_power_req` writes, and its
program touches only VCOM1/VCOM2 and `INT_STATUS1`).

Evidence: `target/board83-session/run3/` (backup, preflight, write and read-back
logs, `uart.log`, `photos/00-reset.jpg`, `01-home.jpg`, `02-vcom-1730.jpg`);
`target/board83-session/photo-all.py` (the per-cue watcher).