# Who fills the EBC window at `0x6BE00000` — the kernel does not

**Loader side:** `research/kernel/LOADER-WINDOW-STAGING.md` — the staging
procedure and the "1 KiB" → "256 KiB" correction (`E-213`).

**Question.** The kernel parses the E-Ink LUT container out of RAM at
`0x6BE00000` (`E-190`). The loader seeds that window with **1 KiB** read from
the NAND's OTP/SysData block pair (`E-194`). **Who writes the container?**

**Answer: the kernel does not, and neither does userspace. The window is
filled before the kernel runs.**

> ⚠️ **Corrected 2026-11-09 (`E-213`):** the "**1 KiB**" in the question is
> **REJECTED** at the byte level — a **unit misreading** of the loader's own
> length operand. `mov r3,#0x200` is a **sector count**, so each of the two
> reads moves **512 sectors = 256 KiB**; the loader seeds the window with **two
> contiguous 256 KiB chunks** (`wav_addr` and `wav_addr + 0x40000`) read from
> **two different NAND blocks** (`0x7FE` primary, `0x7FF` backup — identical
> content). The container therefore *does* reach the window in full. Detailed
> derivation: `research/kernel/LOADER-WINDOW-STAGING.md` §0, §3.

> ### ⇒ `E-194`'s inference is `REJECTED`
>
> `E-194` concluded: *"the **kernel's own NAND path**
> (`epd_lut_from_nand_init`) is the only remaining candidate for the
> container."* **`epd_lut_from_nand_init` performs no NAND access at all.**
> The function name is a misnomer: "from_nand" says where the data
> *originally* came from, not what the function does. Its consequence — "the
> container's source is still unknown" — stands, but the reason changes: the
> container must come from the **loader**, not from the kernel.

---

## 1. The kernel side is a pure consumer

All addresses are virtual; the kernel base is `0xc0408000`, so the file
offset is `v − 0xc0408000`. The mapping was **verified**: `0xc0408034`
disassembles to `orr r0,#2 / mov r5,#0x1f / mcr p15,#0,r5,c3,c0,#0`, which is
exactly `__enable_mmu` per `System.map`.

| # | symbol (address) | what it does |
|---|---|---|
| 1 | `rk29_ebc_probe` (`0xc05a3af0`) | the platform-driver probe; runs at `device_initcall` time (~0.895 s into boot, **before** `init` at ~7 s) |
| 2 | `platform_get_resource_byname` (`0xc05cf290`) at `0xc05a4090` | `r0=pdev`, `r1=0x200` (`IORESOURCE_MEM`), `r2=0xc086348d` = `"ebc buf"` |
| 3 | — the resource | `start=0x6BE00000, end=0x6BEFFFFF, name="ebc buf", flags=0x200` (board-data record at `0xc08ed490`: `00 00 e0 6b | ff ff ef 6b | 8d 34 86 c0 | 00 02 00 00`) |
| 4 | `__arm_ioremap` (`0xc0438058`) at `0xc05a40d0` | maps `res->start`; result → `ebc+0x16c` |
| 5 | `get_lut_position` (`0xc05a5500`) at `0xc05a40dc` | **`mov r0,#1 ; bx lr`** → 1 → the NAND path is taken, `epd_lut_from_spi_init` is **never executed** |
| 6 | `epd_lut_from_nand_init` (`0xc05a0fd0`) at `0xc05a40f4` | stores the pointer into the global LUT struct, then `bl epd_lut_analying`. **No flash access.** |
| 7 | `epd_lut_analying` (`0xc05a0e30`) | **pure RAM parser**: `size=u32@+0` (reject `>0x40000`), `crc32(buf,size)` vs `u32@+size`, tag `"Einks"`/`"OED"` at `+0x1C`, 256 XOR weights at `+0x6D0` |
| 8 | failure path | `printk("=========lut error==========\n")` at `0xc05a4104` — **unconditional**, no loglevel guard |

## 2. Four independent proofs that no kernel code writes the window

**Proof 1 — the address is never hardcoded in code.** The aligned 32-bit word
`0x6BE00000` occurs **once** in the whole 5 339 176-byte image, and it is the
board-data *resource record*, not code. (A second apparent hit at `0xc0512311`
is an **odd-offset** byte coincidence spanning an `mvn r0,#0` and a `bl`.)

**Proof 2 — the E-Ink code region makes zero MTD/NAND calls.** All 131
distinct `BL` targets from `0xc05a07c8`–`0xc05a9400` (`epd_lut_*`, `epd_*`,
`ebc_*`, `zip_*`) were enumerated. The only storage-related callees are
`SPIFlashRead` / `SPIFlashWrite` / `Sector_Erase` — inside the **dead** SPI
path (`0xc05a13d4`–`0xc05a19f0`) — and zlib. `mtd_read` (`0xc05ea938`),
`rknand_read` (`0xc05ebcbc`), `part_read` (`0xc05e8918`) and
`mtdblock_readsect` (`0xc05eb614`) have **no caller inside this region**. The
only grep "hits" are false positives: `block`ing_notifier_call_chain, and the
word "nand" inside the *name* `epd_lut_from_nand_init`.

**Proof 3 — the buffer pointer is written once and never used again.**
`ebc+0x16c` is stored once (`0xc05a40d4`) and read by no other E-Ink code.
The global LUT struct `0xc095d438` has exactly **five** literal reference
sites, all inside the LUT functions (`0xc05a07f8`, `0xc05a083c`,
`0xc05a0e28`, `0xc05a1038`, `0xc05a1320`). No other driver requests
`"ebc buf"`: `rk29fb_probe` references only `"lcdc reg"` and `"win1 buf"`, and
`"ebc buf"` has exactly **one** code reference site in the whole kernel —
`rk29_ebc_probe`. *(This corrects `E-113`'s "rk29-fb requests … ebc buf".)*

**Proof 4 — the userspace side cannot do it either.**
`epd.rk29board.so` is a **userspace** shared object, **not** a kernel module
(its strings are `__android_log_print`, `HMI`, `EpdHalStub`,
`epd_module_methods`). Its PLT imports are exactly:

```text
ioctl, malloc, memset, open, close, free, __android_log_print
```

— **no `read`, no `lseek`, no `mmap`**. It opens `/dev/graphics/fb0` and
issues `ioctl(fd, 0x6006, …)`; it exports `epd_device_open/close`,
`epd_get_status`, `epd_reset_display`, `epd_repaint_display`. It cannot read
NAND. And the LUT is parsed **once**, at probe time — the only callers of
`epd_lut_from_nand_init`/`epd_lut_analying` are the probe and the dead SPI
init. `ebc_mmap` (`0xc05a4be0`) maps the **DSP buffer pool**
(`ebc_phy_buf_base_get` → `remap_pfn_range`), not the LUT window; the EBC
ioctl set `0x7000`–`0x7003` neither copies into the LUT buffer nor re-runs
the parse.

## 3. The loader side, verified independently

`/tmp/loader-out/FlashBoot.dec.bin`, the `WAV_ADDR:` handler (file offsets
`0x161dc`–`0x1624c`):

```text
0161fc  mov  r4, r0                ; r4 = WAV_ADDR
01620c  add  r0, r4, #0xa0000000   ; guard: only 0x60000000..0x7fffffff accepted
016218  mov  r1, #0                ; offset in unit
01621c  mov  r3, #0x200            ; len = 512 sectors  (E-213: not bytes)
016220  mov  r0, r1                ; index 0  -> block 0x7FE
016224  mov  r2, r4                ; dest = wav_addr
016228  bl   0x58c0                ; nand_read_unit
01622c  mov  r3, #0x200            ; len = 512 sectors  (E-213: not bytes)
016230  add  r2, r4, #0x40000      ; dest = wav_addr + 0x40000
016238  mov  r1, #0                ; offset in unit
01623c  mov  r0, #1                ; index 1  -> block 0x7FF
016240  ldr  r1, [r4]              ; first u32 of what was just read
016248  blx  0x19254               ; printf("wav = %x")
```

**The loader stages exactly 1 KiB into the 1 MiB window: 512 B at `+0` and
512 B at `+0x40000`.**

⚠️ **Corrected 2026-11-09 (`E-213`):** **REJECTED** — a **unit misreading**
(the operand `mov r3,#0x200` is a **sector count**, not a byte count). The
loader stages **two contiguous 256 KiB chunks** — 512 sectors each — at `+0`
and at `+0x40000`, read from **two different NAND blocks** (`0x7FE` primary,
`0x7FF` backup) with identical content; `0x40000` is exactly the byte length
of one read. See `research/kernel/LOADER-WINDOW-STAGING.md` §1–§3.

## 4. The open conflict, stated plainly — **closed 2026-11-09 (`E-210`)**

* The loader stages **1 KiB**; the container's size field (the kernel's own
  rule: `u32` at `+0`) is **`0x9714` = 38 676** (the value the loader prints
  as `wav = 9714` — **hex**). A CRC over 38 676 bytes cannot match a window
  holding 512 valid bytes ⇒ the probe should print
  `=========lut error==========`.
* But the live boot capture (`research/device/uart/live/boot-20261108-deshuffled.log`,
  32 KB, covering 0 → 16 s) shows **no** such line, and it is an
  **unconditional** `printk` at the same level as `rk29_ebc io mux set ok!`,
  which *is* present.
* ⇒ on the live device the parse **appears to succeed**, so the window must
  have held a valid container — i.e. **more than the 2 × 512 B this handler
  stages**. Two writers remain: **(a)** the loader stages the container by a
  *different* route — the RKFW/resource-entry copy; `E-096`'s OEM packet
  already places `poweron.rkl` at `0x6be25800`, `poweroff.rkl` at `0x6be84800`
  and `lowpower.rkl` at `0x6bee3800` **in the same window** — or **(b)**
  `research/kernel/WAVEFORM-SOURCE.md` has not yet found that route.

> ⚠️ **Corrected 2026-11-09 (`E-213`):** the bullet above is **REJECTED** — a
> **unit misreading** of the loader's length operand (`mov r3,#0x200` is a
> **sector count**, not a byte count). The loader stages **two contiguous
> 256 KiB chunks** (512 sectors each) at `+0` and `+0x40000`, from **two
> different NAND blocks** (`0x7FE` / `0x7FF`), so the window holds the
> **complete** container and the CRC over its 38 676 bytes **does** match — the
> "the probe should print `lut error`" premise never held. See
> `research/kernel/LOADER-WINDOW-STAGING.md` §0, §3.

**✅ ANSWERED 2026-11-09 (`E-210`):** the window **does** hold the complete
container at run time — measured by reading the loader's own SDRAM and
comparing it byte for byte with the container recovered from the NAND
(`E-209`): **two identical copies**, at `0x6BE00000` and `0x6BE40000`, each
holding the container's 38 676 bytes plus the IDB metadata that follows it, and
the RKFW resource slots at `+0x84800` / `+0xE3800` are there too. Full detail
and the runnable check: **`research/kernel/EBC-WINDOW-RUNTIME.md`**
(`scripts/loader-window-verify.py`).

## 5. The live experiment that settles it

**Dump the window from the running device and compare it with the loader's
source block.** Read-only, and the board has a root shell:

```bash
# the window itself — 4 KiB at 0x6BE00000 (skip = 0x6BE00000 / 4096 = 27616)
dd if=/dev/mem bs=4096 skip=27616 count=1 | hexdump -v
# check: +0x00 = 14 97 00 00 (0x9714 = 38 676), +0x08 = "rkf:v",
#        +0x1C = "Einks"/"OED", +0x2C = the panel code
#        +0x6D0 = the 256 weights
```

**⚠️ Measured 2026-11-09: `/dev/mem` cannot serve that address at all.**
`/proc/iomem` on the running board reads `60000000-6bdfffff : System RAM`
and then, *separately*, **`6be00000-6befffff : ebc buf`** — the window is a
resource region of its own, not RAM, and a read of it stalls on the bus
instead of returning an error. ⇒ the container had to be recovered from the
**NAND side**, through the loader's `i` door, and it was (`E-209`).

If `/dev/mem` refuses the address (it sits just past the kernel's
`System RAM` window `0x60000000`–`0x6BDFFFFF`), the driver already has a
sanctioned door: **`ebc_dbg` bit 3** (`epdlut_dir`),

```bash
echo 11111 > /sys/devices/platform/rk29-ebc.0/ebc_dbg   # all five bits
# trigger one refresh, then:
dmesg | busybox tail -40
```

## 6. Unknowns / risks

* ~~The **absolute NAND offset** of the loader's two reads~~ — **resolved**
  (`E-203`): the FTL block stride is 2 MiB, so the pair sits at byte
  `0xFFC00000` / `0xFFE00000` (sector `0x7FE000` / `0x7FF000`), and the
  container was read out of exactly there (`E-209`).
* ~~What fills the window with a **complete** container~~ — **resolved**
  (`E-210`): the loader stages the whole block pair, **twice**, at `+0` and
  `+0x40000` — **two contiguous 256 KiB chunks**, 512 sectors each, read from
  the two different blocks `0x7FE`/`0x7FF` (`E-213`); see §4 and
  `research/kernel/EBC-WINDOW-RUNTIME.md`.
* `ebc_io_init` (`0xc0448064`), which prints `rk29_ebc io mux set ok!`, has
  no direct `BL` caller — it belongs to the board IO-init function-pointer
  family (`rk29_lcd_io_init`, `spi_io_*`, `ebc_vcom_power_*`), so its
  ordering relative to the probe's LUT init is not fixed. This does not affect
  the conclusion: `=========lut error==========` is absent from the *entire*
  boot capture.
* Nothing was executed from the firmware and nothing was written to the
  device.
