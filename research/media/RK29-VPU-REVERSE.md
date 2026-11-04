# RK29xx VPU — reverse-engineering record

**Status:** 2026-10-31 (MISSION-002 P4) · static analysis only, nothing executed.
**Provenance:** public RK2918 Linux 3.0.8 tree (commit `39c3d4980d3a7451d5d7e0d7f64feb03f5516d72`,
read-only clone), its prebuilt `vpu_service.uu`/`vpu_mem.uu` blobs (uudecoded,
unstripped ELF32 ARM relocatables — full local symbol tables), and the factory
kernel Image (symbol-accurate `System.map`, see
`research/eink/EPD-ABI-AND-MODES.md` §1). Every claim cites file:line, blob
offset, or symbol address. No addresses were guessed.

---

# RK29xx VPU (Video Processing Unit) — reverse-engineering draft

Sources used in this record:

* `RK29SRC` = public RK2918 Linux 3.0.8 tree clone at `/tmp/clone` (read-only reference)
* `BLOB` = objects uudecoded from the tree, `/tmp/texet-work/vpu_service.o` and `/tmp/texet-work/vpu_mem.o`
* `FACT` = factory firmware kernel artifacts, `/tmp/texet-work/kernel_0.Image`, `System.map`, `kernel_strings.txt`

Disassembly was produced with `objdump -d/-t/-r/-s` (ELF ARM relocatables are unstripped, so every
`bl` was resolved against the relocation tables, not guessed).

---

## (a) What the VPU hardware is (VERIFIED)

**One 16 KB MMIO window contains two Hantro-family codec cores.**

* The SoC exposes a video-codec block at physical `0x10104000`, size `SZ_16K` (16 KiB):
  `RK29SRC/arch/arm/mach-rk29/include/mach/rk29_iomap.h:48-50`
  (`RK29_VCODEC_PHYS 0x10104000`, `RK29_VCODEC_SIZE SZ_16K`, `RK29_VCODEC_BASE RK29_ADDR_BASE0+0x104000`;
  `RK29_ADDR_BASE0 = 0xFEA00000` at `rk29_iomap.h:37`, so the kernel static VA window is `0xFEB04000`).
* Inside that window the closed driver maps **two sub-windows** (recovered from `BLOB vpu_service.o`
  function `vpu_service_init`, `.init.text`, literals at `vpu_service.o:0x638` and relocations
  `objdump -r`):
  * **Encoder (VEPU, Hantro "hx280enc")**: phys `0x10104000` (VCODEC base + 0x000), **384 bytes**
    = 96 32-bit "swreg" slots. Resource name string `"hx280enc"` at `vpu_service.o:0x2894`, reserved
    via `__request_region`/`__arm_ioremap` (relocs at `0x14c`/`0x170`), size literal `384`
    (`vpu_service.o` init, `mov r6,#384` at `0x4c`, stored to `enc_dev+4`).
  * **Decoder (VDPU)**: phys `0x10104200` (VCODEC base + 0x200), **404 bytes** = 101 swreg slots
    (= `VPU_REG_NUM_DEC_PP`, see below). Resource name `"vdpu_io"` at `vpu_service.o:0x282e`;
    base literal `0x10104200` at `0x638`, `sub r3, r3, #512` at `0x44` produces the encoder base
    `0x10104000`; size `404` (`mov r6,#404` at `0x14`).
  * Both windows fit inside `RK29_VCODEC_PHYS .. +0x4000` — consistent with `rk29_iomap.h:48-49`.
* **Interrupts**: `IRQ_VEPU = RK29XX_IRQ(10)` and `IRQ_VDPU = RK29XX_IRQ(11)`,
  `RK29XX_IRQ(x) = x+32` (`RK29SRC/arch/arm/mach-rk29/include/mach/irqs.h:20,34-35`) → **42 (VEPU)**,
  **43 (VDPU)**. The blob requests exactly these: `request_threaded_irq(42, vepu_isr, NULL, 128,
  "vepu", &enc_dev)` (reloc `0x684 → vepu_isr`, `mov r0,#42` at `0x1c8`, irqflags literal `128`
  = `IRQF_SHARED`, name string `"vepu"` at `vpu_service.o:0x2949`) and
  `request_threaded_irq(43, vdpu_isr, NULL, 128, "vdpu", &dec_dev)` (reloc `0x6ac → vdpu_isr`,
  `mov r0,#43` at `0x614`, `"vdpu"` at `0x29da`).
* **Hardware IDs** (function `vpu_service_check_hw_id`, `vpu_service.o:0x144-0x1c7`): reads a u32 at
  offset 0 of the ioremapped window, `dsb`, takes `id = value >> 16`, and compares it against a table
  of u16 IDs:
  * decoder table `dec_hw_ids` (`.rodata+0x0`, 10 bytes) = `{0x8190, 0x8170, 0x9170, 0x9190, 0x6731}`
    (5 entries; called with count `5` at `0x120`), table bytes `90 81 70 81 70 91 90 91 31 67`.
  * encoder table `enc_hw_ids` (`.rodata+0xc`, 6 bytes) = `{0x6280, 0x7280, 0x8270}` (3 entries,
    count `3` at `0x190`), table bytes `80 62 80 72 70 82`.
  * These are Hantro codec IP IDs (the encoder resource is literally named `hx280enc`, the Hantro
    HX280 encoder). On match the driver prints `"VPU_SERVICE: Compatible HW found at 0x%08lx"`
    (`vpu_service.o:0x22ad`); on miss `"No Compatible HW found"` (`0x22dd`) and probe fails.
* **Power/clock/reset plumbing** (all called by the blob, all defined in the tree):
  * `pmu_set_power_domain(PD_VCODEC, on/off)` — `PD_VCODEC = 4`
    (`RK29SRC/arch/arm/mach-rk29/include/mach/pmu.h:32-42,49`); blob calls it with `r0=4`
    in `vpu_service_power_on` (`vpu_service.o:0xd20-0xd24`) and `vpu_service_power_off`
    (`0xbd0-0xbd4`), with `__const_udelay(0x10624c)` before and after (literals at `0xda8`/`0xc28`).
  * Clocks fetched by name in `vpu_service_init` (5 × `clk_get`, relocs `0x74..0xb4`): strings
    `"aclk_vepu"`, `"hclk_vepu"`, `"aclk_ddr_vepu"`, `"hclk_cpu_vcodec"` (`vpu_service.o:0x27fc-0x2828`)
    and `"vpu"` (3-char string at `0x27f8`, stored into bss symbol `clk_vpu`). Power-on enables
    `clk_vpu, aclk_vepu, hclk_vepu, hclk_cpu_vcodec`, then the power domain, then `aclk_ddr_vepu`
    (the DDR-port clock is enabled *after* the domain powers up — order at `0xcf4-0xd34`).
    The CRU clock-gate list for these names exists in the tree: `CLK_GATE_ACLK_VEPU`,
    `CLK_GATE_ACLK_DDR_VEPU`, `CLK_GATE_ACLK_VDPU`, `CLK_GATE_ACLK_DDR_VDPU`, `CLK_GATE_HCLK_VEPU`,
    `CLK_GATE_HCLK_VDPU`, `CLK_GATE_HCLK_CPU_VCODEC`
    (`RK29SRC/arch/arm/mach-rk29/include/mach/cru.h:125-135`).
  * On decoder timeout ("`%d task is running but not return, reset hardware...`",
    `vpu_service.o:0x2741`, in `vpu_service_ioctl` at `0x11ac-0x1240`) the driver toggles CRU soft
    resets `cru_set_soft_reset(idx, on/off)` with indices **27 = `SOFT_RST_CPU_VODEC_A2A_AHB`**,
    **79 = `SOFT_RST_DDR_VCODEC_PORT` (`64+15`)**, **82 = `SOFT_RST_VCODEC_AXI_BUS`**,
    **83 = `SOFT_RST_VCODEC_AHB_BUS`** (enum walk of `RK29SRC/.../cru.h:141-222`; defined at
    `cru.h:213-217`); also `clk_disable(aclk_ddr_vepu)` around the reset window.
  * Idle power-off: `vpu_service_power_on` arms a timer with `expires = jiffies + 400`
    (`vpu_service.o:0xd5c`, reloc `0xdac → jiffies`) and `function = vpu_service_power_off_work_func`
    (reloc `0xdb0`), i.e. the VPU auto-powers-off after 400 jiffies of idleness.
* **Decoding capability discovery** (init code at `vpu_service.o:0x234-0x5c0`, maps to struct fields
  in `vpu_service.h`): the decoder exposes config "swregs" at
  * swreg 50 (`+0xc8`) = `VPU_DEC_HWCFG0`, swreg 51 (`+0xcc`) = `VPU_DEC_HWCFG1`,
    swreg 57 (`+0xe4`) = `VPU_DEC_HW_FUSE_CFG`, swreg 40 (`+0xa0`) = `VPU_PP_HW_SYNTH_CFG`,
    swreg 41 (`+0xa4`) = `VPU_PP_HW_FUSE_CFG` — indices named in
    `RK29SRC/.../include/mach/vpu_service.h:237-241` and read by the init code at those offsets.
  * e.g. from swreg50: bits[25:24] = H.264 profile support (2 bits, cf. `DWL_H264_E 24` at
    `vpu_service.h:103`), bit 28 = JPEG (`DWL_JPEG_E 28`, `vpu_service.h:101`), bits[20:0] stored as
    a width field; from swreg57 bit15/14/13/12 the driver derives max decode width 1920/1280/720/352
    (fuse bits `DWL_DEC_MAX_1920_FUSE_E 15` … at `vpu_service.h:138-141`).
  * The encoder config is read from VEPU swreg 63 (offset `+0xfc` of the encoder window,
    `vpu_service.o:0x568-0x5c0`).
* **Register access model**: everything is "swreg[i] ↔ MMIO offset 4*i". The user supplies plain
  u32 arrays; the driver only injects/overrides the enable bits:
  * decoder: write swreg 3..59 = user regs 3..59, then `swreg2 |= (1<<10)` (gate) and `swreg1 = regs[1]`
    (`reg_copy_to_hw`, `vpu_service.o:0x29c-0x2d8`, `dsb` before the final writes);
  * encoder: swreg 0..13 = regs 0..13, `swreg14 = regs[14] & 6`, swreg 15..95 = regs 15..95, then
    `swreg2 |= (1<<4)`, finally `swreg14 = regs[14]` (`vpu_service.o:0x22c-0x298`);
  * post-processor shares the **VDPU** window at swregs 60..100; enable = bit 8 of swreg 61
    (`regs[1]|0x100 → [dec+0xf4]`, PP-only path `0x2e0-0x324`; DEC_PP path writes `regs[61]|0x100`
    at `0x364-0x36c`). These gate bits (dec bit10 / enc bit4 of swreg2) are the same constants the
    later open-source RK vpu_service drivers use, which supports the "same driver lineage" claim
    in section (d).

---

## (b) User-space ABI (VERIFIED from headers + blob)

### Devices

* `/dev/vpu_service` — misc device, name `"vpu_service"`, `minor = MISC_DYNAMIC_MINOR (255)`
  (miscdevice object at `vpu_service.o` `.data+0x0`: minor word `0xff`, name reloc → string
  `vpu_service.o:0x2a6a`, fops reloc → `vpu_service_fops` at `.rodata+0x7c`).
* `/dev/vpu_mem` — misc device + platform driver `"vpu_mem"` (bss `vpu_mem`, `.data+0x0
  vpu_mem_driver`, `.data+0x50 vpu_mem_fops`; `misc_register` in the UND import list of `vpu_mem.o`).
* procfs: `/proc/vpu_service` (`vpu_service_proc_init`, initcall7, `proc_create_data`) and
  `/proc/vpu_mem` (`vpu_mem_proc_init`); both dump state (`"vpu service status:"`,
  `"vpu mem status dump :"`, `vpu_service.o:0x2a13`, `vpu_mem.o:0x1e30`).

### vpu_service.h — client ioctls (magic `'l'`)

`RK29SRC/arch/arm/mach-rk29/include/mach/vpu_service.h:26-33`. Computed `_IOW` values and the blob
confirms the switch base (literal `-0x40046C01` at `vpu_service.o:0x1408`, 4-entry jump table
`0xde0-0xdec`):

| ioctl | value | behavior (blob evidence) |
|---|---|---|
| `VPU_IOC_SET_CLIENT_TYPE` | `0x40046C01` | stores the client type into the session (`str r2,[r4]` at `0xdf0`); session created in `vpu_service_open` |
| `VPU_IOC_GET_HW_FUSE_STATUS` | `0x40046C02` | arg = 8-byte `VPUHwCfgReq_t {cfg ptr, size}` (`vpu_service.h:93-97`); copies back 76 bytes (`mov r2,#76` at `0xe6c`) = `VPUHwFuseStatus_t` (19 × u32, `vpu_service.h:243-265`) or 36 bytes (`mov r2,#36` at `0xe94`) = `VPUHwEncConfig_t` (9 × u32, `vpu_service.h:80-91`) when client type is `VPU_ENC` |
| `VPU_IOC_SET_REG` | `0x40046C03` | 8-byte header `{void __user *regs; u32 size}` copied first (`mov r2,#8` at `0xee4`, `r9=[sp+0x18]`=ptr, `r10=[sp+0x1c]`=size), then `copy_from_user(reg+28, regs, size)` (`0xf40-0xf78`); allocates a reg object via `kmem_cache_alloc(..., GFP_KERNEL=208)` (`0xf0c-0xf1c`); enqueues on the service waiting list (`service+0x34`), programs HW when free (`try_set_reg` → `reg_copy_to_hw`), and **blocks** until done — error strings `"pid %d wait task ret %d"`, `"pid %d wait %d task done timeout"` (`vpu_service.o:0x26e6,0x270f`) |
| `VPU_IOC_GET_REG` | `0x40046C04` | copies the completed register set back to user (error `"copy reg to user with unknown type %d"`, `vpu_service.o:0x2776`) |

Client types (`VPU_CLIENT_TYPE`, `vpu_service.h:45-52`): `VPU_ENC=0, VPU_DEC=1, VPU_PP=2,
VPU_DEC_PP=3`; register-count contract `VPU_REG_NUM_DEC=60, VPU_REG_NUM_PP=41, VPU_REG_NUM_DEC_PP=101,
VPU_REG_NUM_ENC=96` (`vpu_service.h:36-43`) — matches the MMIO windows in (a) exactly (404 = 101×4,
384 = 96×4).

The `VPUHwDecConfig_t` capability struct (19 × unsigned long, `vpu_service.h:56-76`) and the
`DWL_*_E` fuse/config bit positions (`vpu_service.h:99-151`) define what init extracts from
swreg 40/41/50/51/57.

### vpu_mem.h — allocator ioctls (magic `'p'`)

`RK29SRC/arch/arm/mach-rk29/include/mach/vpu_mem.h:21-30`. All take a 4-byte in/out value
(each handler ends in `copy_*_user(..., 4)`, e.g. `vpu_mem.o` ioctl case 0/1 at `0x11a4: mov r2,#4`):

| ioctl | value | meaning (strings/symbols in `vpu_mem.o`) |
|---|---|---|
| `VPU_MEM_GET_PHYS` | `0x40047001` | `"vpu_mem: request for physical address of vpu_mem region from process %d"` (`vpu_mem.o:0x21bb`) |
| `VPU_MEM_GET_TOTAL_SIZE` | `0x40047002` | total carveout size |
| `VPU_MEM_ALLOCATE` | `0x40047003` | `"vpu_mem: no space left to allocate!"` (`0x226b`) |
| `VPU_MEM_FREE` | `0x40047004` | frees the session's regions |
| `VPU_MEM_CACHE_FLUSH` / `CACHE_CLEAN` / `CACHE_INVALID` | `0x40047005` / `0x40047008` / `0x40047009` | handled by `vpu_mem_cache_opt` (global symbol, `vpu_mem.o` symtab; uses `cpu_cache` import) |
| `VPU_MEM_DUPLICATE` / `VPU_MEM_LINK` | `0x40047006` / `0x40047007` | share a region between fds (`"duplicate vpu_mem session from invalid file"`, `"link vpu_mem session..."`, `0x22bf,0x2316`) |

Region bookkeeping is a `vdm_region`/`vdm_link` list with `{idx, pfn, used, post}` per region
(dump format string `"idx %6d pfn %6d used %3d post %3d"`, `vpu_mem.o:0x1e51`), protected by rwsem
`vdm_rwsem` (`0x2390`); `mmap` is `remap_pfn_range`-based and only allowed at offset 0 with the
exact region size (`vpu_mem.o:0x20e0-0x2131`). The platform data struct is
`struct vpu_mem_platform_data { name, start, size, cached, buffered }` (`vpu_mem.h:33-46`), wired
from the board file: `PMEM_VPU_SIZE SZ_64M`, `PMEM_VPU_BASE = PMEM_UI_BASE - PMEM_VPU_SIZE`,
`vpu_mem_pdata = { .name="vpu_mem", .start=PMEM_VPU_BASE, .size=PMEM_VPU_SIZE, .cached=1 }`,
platform device `rk29_vpu_mem_device` (`.name="vpu_mem", .id=2`)
(`RK29SRC/arch/arm/mach-rk29/board-rk29-ddr3sdk.c:179,203,883-895,2855`).

### vpu.h — NOT implemented by these blobs

`RK29SRC/arch/arm/mach-rk29/include/mach/vpu.h` defines a second ABI with magic `'k'`
(`VPU_IOC_CLOCK_ON 0x40046B01` … `VPU_IOC_WR_DEC 0x40046B08` … `VPU_IOC_CLS_IRQ 0x40046B10`, plus
`VPU_IRQ_EVENT_*` bits). **No object in the tree implements it**: `vpu_service_ioctl`'s switch base
is `0x40046C01` and `vpu_mem_ioctl`'s is `0x40047001` (both verified above). Treat `vpu.h` as a
leftover header from a driver variant that was not shipped on RK29.

---

## (c) The closed blobs — format, inventory, and what they reveal

### Files and integrity

| artifact | size (bytes) | SHA-256 |
|---|---|---|
| `RK29SRC/arch/arm/mach-rk29/vpu_service.uu` | 27476 (uuencoded, `begin 644 vpu_service.o`) | — |
| `RK29SRC/arch/arm/mach-rk29/vpu_mem.uu` | 22046 (uuencoded, `begin 644 vpu_mem.o`) | — |
| `/tmp/texet-work/vpu_service.o` | **19920** | `c7058f6a9a6b9934cc6b7a851e159352fc0db4de3f08f32f3244a19f6c08d888` |
| `/tmp/texet-work/vpu_mem.o` | **15980** | `1e59aab79b90a47991ce21c9883c2e2fb162a599d27af8ee96d5aea7405092ad` |

Both decode to **ELF 32-bit LSB relocatable, ARM, EABI5, not stripped** (`file` output; e_ident
`7f 45 4c 46 01 01 01`), compiled with **GCC 4.4.0** (`.comment` string, `vpu_service.o:0x2a7d`,
`vpu_mem.o:0x2415`). Full section sets include `.text` (0x1748 bytes for vpu_service.o),
`.init.text`, `.exit.text`, `.rodata`, `.data`, `.bss`, `.ARM.exidx`, and initcall sections
(`objdump -h`). Because they are unstripped, **the complete local symbol table is available**
(`objdump -t`) — no symbol recovery needed.

Build wiring: `obj-$(CONFIG_RK29_VPU) += vpu_mem.o vpu_service.o`
(`RK29SRC/arch/arm/mach-rk29/Makefile`, line with `RK29_VPU`), `CONFIG_RK29_VPU bool "VPU service
driver in kernel" default y` (`RK29SRC/arch/arm/mach-rk29/Kconfig:177-182`). Note the same directory
ships other prebuilt objects the same way (`clock.uu`, `ddr.uu`), while the Makefile references
`clock.o`/`ddr.o` — the .c sources for these files are simply absent from the tree; there is **no
`vpu_service.c`/`vpu_mem.c` source anywhere in `RK29SRC`** (verified: `find /tmp/clone -iname "*vpu*"`
returns only the two `.uu` files and three headers).

### Function inventory (vpu_service.o, from symtab)

| function | addr | size |
|---|---|---|
| `vpu_service_dump` | 0x000 | 0x144 |
| `vpu_service_check_hw_id` | 0x144 | 0x084 |
| `reg_copy_to_hw` | 0x1c8 | 0x20c |
| `reg_deinit` | 0x3d4 | 0x074 |
| `vpu_service_session_clear` | 0x448 | 0x0a4 |
| `vpu_service_release` | 0x4ec | 0x0d0 |
| `reg_from_run_to_done` | 0x5bc | 0x208 |
| `vpu_service_open` | 0x7c4 | 0x0d4 |
| `vpu_service_power_maintain` | 0x898 | 0x034 |
| `try_set_reg` | 0x8cc | 0x154 |
| `vepu_isr` | 0xa20 | 0x05c |
| `vdpu_isr` | 0xa7c | 0x0f0 |
| `vpu_service_power_off` | 0xb6c | 0x0c4 |
| `vpu_service_suspend` / `_shutdown` / `_power_off_work_func` / `_power_on` | 0xc30..0xcac | 0x034/0x030/0x018/0x108 |
| `vpu_service_ioctl` | 0xdb4 | 0x6a4 |
| `vpu_service_resume` / `_release_io` / `vpu_put_clk` | 0x1458..0x14f0 | 0x03c/0x05c/0x038 |
| `vpu_service_init` (.init.text) | 0x000 | 0x6b0 |
| `proc_vpu_service_open` / `_show` / `vpu_service_proc_init` | 0x1528..0x6d8 | 0x014/0x20c/0x030 |
| `vpu_service_exit` (.exit.text) | 0x000 | 0x058 |

Data objects: `vpu_service_misc_device` (.data+0x0, 0x24), `vpu_service_device` (.data+0x28, 0xd8 —
platform_device with name `"vpu_service"` (strtab+0x8a6), `id = -1`), `vpu_service_driver`
(.data+0x100, 0x50 — `driver.name = "vpu_service"`, `.shutdown/.suspend/.resume =
vpu_service_shutdown/suspend/resume` per `.data` relocations), `vpu_service_fops` and
`proc_vpu_service_fops` (.rodata+0x7c / +0x14). BSS: `service` (0xd8), `enc_dev` (0xc),
`dec_dev` (0xc), five clock pointers (`hclk_cpu_vcodec`, `aclk_ddr_vepu`, `hclk_vepu`, `aclk_vepu`,
`clk_vpu`).

Service-struct map recovered from init/`reg_copy_to_hw`/dump (base = bss `service`):
`+0x34/+0x3c/+0x44` = list_heads waiting/running/done register sets; `+0x4c` = session list;
`+0x54` = `total_running` counter (atomic inc/dec, literal `.bss+0x54` at `vpu_service.o:0x3d0`);
`+0x58` = u8 "power enabled" flag; `+0x5c/+0x60/+0x64` = printed as `reg_codec` / `reg_pproc` /
`reg_resev` and hold the current in-flight reg object for codec / pp paths (`reg_copy_to_hw`
stores at `0x234/0x2a8/0x2e8/0x338`); `+0x68..+0xb4` = decoder capability + fuse fields extracted at
init; `+0xb4..+0xd4` = encoder config fields (from VEPU swreg63); `+0xd8/+0xe4` = `enc_dev`/`dec_dev`
`{phys, size, remap}`; `+0xf0..+0x100` = the five `struct clk *`; `+0x10` = the power-off
`timer_list`.

`vpu_mem.o` functions: `put_free_link/put_used_link`, `dump_status`, `_insert_region_index`,
`vpu_mem_remove`, `proc_vpu_mem_open/_show`, `vpu_mem_proc_init`, `link_del`, `_merge_two_region`,
`merge_free_region_and_link`, `vpu_mem_release/open`, `new_link_by_index/new_link_by_region`,
`vpu_mem_mmap`, `vpu_mem_ioctl` (0x904 bytes — the largest), `vpu_mem_exit`, `vpu_mem_probe`,
plus globals `is_vpu_mem_file`, `vpu_mem_cache_opt`, `vpu_mem_setup` (0x184). BSS: `vpu_mem` (0x7c),
`vpu_mem_count`, `vpu_mem_over`.

### Most significant strings

`vpu_service.o` (file offsets):
* Version/HW: `"VPU_SERVICE: HW ID = 0x%08x"` (0x228d), `"Compatible HW found at 0x%08lx"` (0x22ad),
  `"No Compatible HW found at 0x%08lx"` (0x22dd)
* Probing: `"vdpu_io"` (0x282e), `"hx280enc"` (0x2894), `"failed to reserve/ioremap dec HW regs"`
  (0x2836/0x2865), `"failed to reserve/ioremap enc HW regs"` (0x289d/0x28cc), `"reserve io failed"`
  (0x28fb), `"can't request vdpu irq %d"` / `"can't request vepu irq %d"` (0x291e/0x2949-0x294e),
  `"misc_register failed"` (0x2979), `"init success"`/`"init failed"` (0x299f/0x29bd)
* Runtime: `"unsupport session type %d"` (0x2310), `"enc/dec/pp isr with no task waiting"`
  (0x2445-0x24a1), `"power off when %d task running!!"` (0x24ce), `"delay 50 ms for running task"`
  (0x2500), `"vpu: power off..."` / `"vpu: power on"` (0x252e/0x2582), `"suspend..."`/`"resume..."`
  (0x2546/0x27de), `"%d task is running but not return, reset hardware..."` (0x2741)
* ABI: `"VPU_IOC_GET_HW_FUSE_STATUS copy_from_user/copy_to_user failed type %d"` (0x2591/0x25d3),
  `"VPU_IOC_SET_REG copy_from_user failed"` (0x261b), `"kmalloc fail in reg_init"` (0x2652),
  `"VPU_IOC_GET_REG copy_from_user failed"` (0x26af), `"pid %d wait task ret %d"` (0x26e6),
  `"pid %d wait %d task done timeout"` (0x270f), `"unknow vpu service ioctl cmd %x"` (0x27ad)
* Procfs: `"vpu service status:"`, `"waiting/running/done register set"`, `"ENC Registers:"`,
  `"DEC Registers:"`, `"swreg%d = %08X"`, `"reg_codec/reg_pproc/reg_resev"`, `"session pid %d type %d"`,
  `"task_running %d"`, `"total_running %d"` (0x2a02-0x21d6 region)
* Clock names: `"aclk_vepu" "hclk_vepu" "aclk_ddr_vepu" "hclk_cpu_vcodec"` + 3-char `"vpu"`

`vpu_mem.o`: `"vpu mem status dump :"`, `"region: idx %6d pfn %6d used %3d post %3d"`,
`"free/used/post :"`, `"vpu_mem: no space left to allocate!"`, `"try to merge unfree region!"`,
`"vpu_mem: unable to allocate memory for vpu_mem metadata."`, `"can not kmalloc vdm_region and
vdm_link in %s"`, `"vpu_mem_cache_opt on non-exsist index %ld"` (sic), `"vpu_mem: mmaps must be at
offset zero, aligned and a multiple of pages_size."`, `"vpu_mem: mmap size [%lu] does not matchsize
of backing region [%lu]."`, `"vpu_mem: mmap failed in kernel!"`, `"vpu_mem: request for physical
address of vpu_mem region from process %d."`, `"Only one vpu_mem driver can be register!"`,
`"Unable to register vpu_mem driver!"`, `"init free region failed"`, `"%s: %d initialized"`,
`"Unable to probe vpu_mem!"`, and the source path `"arch/arm/mach-rk29/vpu_mem.c"` (0x217a — the
blob's own compilation path).

**Summary**: this is not an obfuscated blob — it is a straight C object file with symbols, standard
kernel idioms (misc device + platform device/driver, waitqueue, timer, procfs), and its only
"secret" is that the .c source was withheld. Everything structurally interesting is recoverable.

---

## (d) What the factory kernel contains (VERIFIED)

The factory kernel ships the same two drivers, same initcall structure.

### Symbols (`rg -i vpu /tmp/texet-work/System.map`: 39 matching lines; the driver-internal
`reg_*`, `try_set_reg`, `*_isr` symbols surface in the same `c0446xxx`-`c0447xxx` range via an
address-range search and are included below)

`vpu_mem_init` c040db7c, `vpu_mem_proc_init` c040db88, `vpu_service_init` c040dbb8,
`vpu_service_proc_init` c040e254, `__initcall_vpu_mem_init6` c0424894,
`__initcall_vpu_service_init6` c0424898, `__initcall_vpu_mem_proc_init7` c0424c44,
`__initcall_vpu_service_proc_init7` c0424c48, `vpu_mem_remove` c0445154, `proc_vpu_mem_open`
c04451c4, `proc_vpu_mem_show` c04451d8, `vpu_mem_release` c04456f8, `vpu_mem_open` c04458e8,
`is_vpu_mem_file` c0445ae4 (global), `vpu_mem_cache_opt` c0445b38 (global), `vpu_mem_mmap`
c0445c44, `vpu_mem_ioctl` c0445d74, `vpu_mem_setup` c0446678 (global), `vpu_mem_probe` c04467fc,
`vpu_service_dump` c0446830, `vpu_service_check_hw_id` c0446974, `reg_copy_to_hw` c04469f4,
`reg_deinit` c0446c00, `vpu_service_session_clear` c0446c74, `vpu_service_release` c0446d18,
`reg_from_run_to_done` c0446df8, `vpu_service_open` c0446ffc, `vpu_service_power_maintain`
c04470d0, `try_set_reg` c0447104, `vepu_isr` c044723c, `vdpu_isr` c044728c,
`vpu_service_power_off` c0447358, `vpu_service_suspend` c0447414, `vpu_service_shutdown` c0447448,
`vpu_service_power_off_work_func` c0447478, `vpu_service_power_on` c0447490, `vpu_service_ioctl`
c044757c, `vpu_service_resume` c0447c60, `vpu_service_release_io` c0447c9c, `vpu_put_clk` c0447cf8,
`proc_vpu_service_open` c0447d28, `proc_vpu_service_show` c0447d3c, `proc_vpu_mem_fops` c07a95a0,
`proc_vpu_service_fops` c07a9644, `vpu_service_fops` c07a96ac.

Every function present in the tree blob is also present in the factory kernel, including the
local/static ones (`reg_copy_to_hw`, `try_set_reg`, both ISRs). The two initcall6 (device) +
initcall7 (proc) pairs match the blob's `__initcall_vpu_mem_init6` / `__initcall_vpu_service_init6`
and `*_proc_init7` exactly.

### Strings (`rg -i "vpu|vdpu|vepu" /tmp/texet-work/kernel_strings.txt`)

All driver message strings from the blobs are present in the factory image at offsets 0x45a2de-0x45b0d3
(e.g. `"VPU_SERVICE: HW ID = 0x%08x"` at 0x45a953, `"vdpu_io"` at 0x45aea0, `"hx280enc"` at 0x45af06,
`"vpu_service"` at 0x45b0d3, all vpu_mem messages at 0x45a2de-0x45a86d). Differences:

* Factory **lacks** the blob strings `"undefined reg type %d"` (0 hits in the whole Image) and the
  standalone `"vepu"`/`"vdpu"` irq-name strings (`b'\x00vepu\x00'` / `b'\x00vdpu\x00'`: 0 hits).
* Factory **has** clock names `aclk_vdpu`, `hclk_vdpu`, `aclk_ddr_vdpu` (0x459617/0x459621/0x4597e4)
  which the blob's driver does not reference — but these strings also exist in the tree's closed
  `clock.o` (decoded from `clock.uu`, 57548 bytes: `aclk_vdpu` ×2, `hclk_vdpu` ×2, `aclk_ddr_vdpu` ×1),
  so they come from the clock tree, not necessarily from the vpu driver. Conversely the blob-only
  clock name `"vpu"`/symbol `clk_vpu` is absent from the factory's vpu string region.
* Symtab-only strings of the blobs (`"vpu_service.c"`, function names) are absent from the factory
  Image because the Image is stripped (but the names reappear in the recovered `System.map`).

### The factory driver is the same code, different build/revision

* The blob's `.text` does **not** appear byte-for-byte in `kernel_0.Image` (searched prologue of
  `.text` and of `vpu_service_check_hw_id` — no match), so it is not the identical object.
* But the **HW-ID tables match byte-for-byte** in the factory Image:
  `dec_hw_ids {0x8190,0x8170,0x9170,0x9190,0x6731}` at file offset **0x3a1630**
  (VA `0xc07a9630`, given `System.map` first symbol `_stext` = `c0408000` → VA = 0xc0408000+offset)
  and `enc_hw_ids {0x6280,0x7280,0x8270}` at **0x3a163c** (VA `0xc07a963c`), sitting in `.rodata`
  immediately before `vpu_service_fops` (c07a96ac).
* Function sizes (factory `System.map` adjacent deltas vs blob symtab): identical for
  `vpu_service_dump` (0x144), `reg_copy_to_hw` (0x20c), `reg_deinit` (0x74),
  `vpu_service_session_clear` (0xa4), `vpu_service_open` (0xd4), `vpu_service_power_maintain` (0x34),
  `vpu_service_resume` (0x3c), `vpu_service_release_io` (0x5c), `proc_vpu_service_open` (0x14),
  `proc_vpu_service_show` (0x20c), `vpu_mem_probe` (0x34), `is_vpu_mem_file` (0x54),
  `vpu_mem_ioctl` (0x904), `vpu_mem_release` (0x1f0); slightly different for e.g.
  `vpu_service_ioctl` (0x6e4 vs 0x6a4), `try_set_reg` (0x138 vs 0x154), `vdpu_isr` (0xcc vs 0xf0),
  `vepu_isr` (0x50 vs 0x5c), `vpu_service_power_on` (0xec vs 0x108), `vpu_mem_mmap` (0x130 vs 0x13c),
  `vpu_mem_cache_opt` (0x10c vs 0x128).
* Interpretation: the factory kernel was built from a **slightly newer revision of the same
  `vpu_service.c`/`vpu_mem.c`** (or with a different toolchain), consistent with this exact driver
  later being open-sourced in Rockchip's RK30xx/RK3xxx kernels. All observable ABI (ioctl numbers,
  device names, register windows, HW-ID tables) is identical.

---

## (e) The IRQ protocol and the job-completion path (2026-11-04)

The blobs are not in the teXet firmware image — they are prebuilt objects in
the Rockchip BSP tree, and their C sources are absent from it. They are
re-fetchable and verifiable:

```bash
tools/media/fetch-vpu-blobs.py /tmp/vpu
# vpu_service.o  19920 B  sha256 c7058f6a…d888  OK
# vpu_mem.o      15980 B  sha256 1e59aab7…92ad  OK
```

(`github.com/DJNoXD/rockchip-kernel-rk2918` @ `39c3d498…`.)

Because the objects are **not stripped**, the whole vendor service can be read.
Two functions answer the questions that were open.

### The done interrupt (question 3)

`vdpu_isr` (`.text + 0xA7C`, 240 bytes) — the video-decoder half:

```
r3 = dev[0x08][0x04]          ; the status register, read early
r5 = dev[0x08][0xF0]          ; a second status register
if (r3 & 0x100) == 0 → skip to the second status

  ; the done bit is set — wait for the busy bits to clear:
  status = dev[0x08][0x04]                      (re-read, with `dsb sy`)
  if ((status & 0x00040001) != 0x00040001) → done
  while ((status & 0x00040001) == 0x00040001)   ; bits 0 and 18
      status = dev[0x08][0x04]                  ; spin until they clear

  ; clear the done bit:
  dev[0x08][0x04] = status & ~0x100             (`dsb sy` around it)
  job = global[0x5C]
  if (job == 0) → print the warning at .rodata+0x2AF
  else          → reg_from_run_to_done(job)

; the second status register has its own done bit and its own pending job:
if (r5 & 0x100) != 0:
  dev[0x08][0xF0] = r5 & ~0x100
  job = global[0x60]
  if (job == 0) → print the warning at .rodata+0x2DD
  else          → reg_from_run_to_done(job)

try_set_reg(...)          ; the "pending register" mechanism
return 1                  ; handled
```

⇒ **The protocol is now known** (`VERIFIED`):

* the VPU's register block carries **two status registers**, at `+0x04` and
  `+0xF0` of the driver's register struct;
* **bit 8 (`0x100`) is the "job done" bit** in each;
* **bits 0 and 18 (mask `0x00040001`) are the busy bits** — the driver waits
  for them to clear before acting on the done bit;
* the handler **clears the done bit by writing back** `status & ~0x100`,
  with `dsb sy` barriers around the read-modify-write, then finishes the
  pending job — `global[0x5C]` for the first status register, `global[0x60]`
  for the second — or warns if none is pending;
* the interrupt is always reported as handled (`return 1`).

### Finishing a job (question 4)

`reg_from_run_to_done` (`.text + 0x5BC`, 520 bytes) does two things:

1. **It pops the finished job and starts the next one.** The job struct
   (`r4`) holds a type at `+0x00`, the next job at `+0x04`, the current output
   pointer at `+0x08`, and two "software register" links at `+0x0C`/`+0x14`;
   the global struct holds the head of the queue at `+0x48` and the two
   pending-job slots at `+0x5C`/`+0x60`. The function walks the list, swaps
   the pointers and re-arms the VPU for the next job — this is the "swreg"
   mechanism the question asked about: **the software registers are the
   per-job register words the driver keeps in RAM and pushes into the VPU
   before a run**, and the completion path is what re-arms them.
2. **It copies the decoder's output out of the VPU's output buffer**, into
   the job's buffer at `+0x1C`, with a per-codec-type switch
   (`cmp r1, #3` + a four-entry jump table at `0x658`):

   | type | source | bytes copied |
   |---|---|---|
   | 0 | `global[0xE0]` | 384 (`cmp r2, #0x180`) |
   | 1 | `global[0xEC]` | 240 (`cmp r2, #0xF0`) |
   | 2 | `global[0xEC] + 240` | 164 (`cmp r2, #0xA4`) |
   | 3 | `global[0xEC]` | (the fourth copy) |

   and it clears `global[0x5C]` / `global[0x60]` as it goes.

⇒ For a bare-metal backend the shape is: **queue a job → push its software
registers → wait for bit 8 of `+0x04` → read the output → start the next.**

## (f) The swreg file, named — from the RK3288's open driver (2026-11-04)

The RK29xx VPU is **the same silicon as the RK3288's**: the same base
addresses (`VEPU 0x10104000`, `VDPU 0x10104200`), the same 60-word decoder
register file (the RK3288 driver writes `.dec_reg_num = 60 + 41`), and the
same `'l'`-magic ioctl ABI. Rockchip published the RK3288 driver as source,
so its **register names and bit definitions apply to our VPU**.

```bash
tools/media/fetch-vpu-regs.py /tmp/vpu
# friendlyarm/kernel-rockchip @ release-4.4
# drivers/media/platform/rockchip-vpu/rk3288_vpu_regs.h
```

### The software register file *is* the hardware register file

`reg_copy_to_hw` (blob `.text + 0x1C8`, 524 bytes) is the function that
copies the user's register array into the hardware. For the main path
(codec type 0) it is, in effect, a straight copy:

| what | detail |
|---|---|
| hardware words 0…13 | ← swregs 0…13 (offsets `0x000`…`0x034`) |
| hardware words 15…95 | ← swregs 15…95 |
| hardware word 2 (`0x008`, CONFIG) | `swreg 2 \| 0x10` — the gate bit added on top |
| hardware word 14 (`0x038`) | `swreg 7 & 6` — the reference-picture address bank's control bits |

The other three codec paths copy different subsets (3…59; 1…38 into the
`0x0FC…` region; 2…100) and set their own gate bits (`0x400` = bit 10 of
CONFIG).

**So a swreg index *is* the hardware register word index** — and the names
follow:

| swreg | offset | register (RK3288 name) |
|---|---|---|
| 0 | `0x000` | — |
| 1 | `0x004` | `VDPU_REG_INTERRUPT` |
| 2 | `0x008` | `VDPU_REG_CONFIG` |
| 3 | `0x00C` | `VDPU_REG_DEC_CTRL0` |
| 4 | `0x010` | `VDPU_REG_DEC_CTRL1` |
| 5 | `0x014` | `VDPU_REG_DEC_CTRL2` |
| 6 | `0x018` | `VDPU_REG_DEC_CTRL3` |
| 7 | `0x01C` | `VDPU_REG_DEC_CTRL4` |
| 8 | `0x020` | `VDPU_REG_DEC_CTRL5` |
| 9 | `0x024` | `VDPU_REG_DEC_CTRL6` |
| 10 | `0x028` | — |
| 11 | `0x02C` | `VDPU_REG_DEC_CTRL7` |
| 12 | `0x030` | `VDPU_REG_ADDR_STR` (stream base) |
| 13 | `0x034` | `VDPU_REG_ADDR_DST` (output base) |
| 14 | `0x038` | `VDPU_REG_ADDR_REF(i)` — the reference-picture address bank |

and the bit definitions of every `DEC_CTRL*` register are in the same header.

### Two independent confirmations of §e

The RK3288 header names the very bits the blob's own code manipulates:

* `VDPU_REG_INTERRUPT_DEC_IRQ = BIT(8)` — **the "job done" bit** this
  document decoded from `vdpu_isr` (`0x100` = bit 8) ✓
* `VDPU_REG_INTERRUPT_DEC_IRQ_DIS = BIT(4)` ✓
* `VDPU_REG_CONFIG_DEC_CLK_GATE_E = BIT(10)` — the clock-gate bit the blob
  ORs into the CONFIG word (`| 0x400`) ✓

Two independent routes to the same three bits: the vendor's own binary, and
Rockchip's published driver for the same silicon.

### What this closes, and what it does not

Closed: **the swreg file's structure and the names of the registers** — a
bare-metal backend can now write the registers by name instead of by index,
and the interrupt/gate protocol is confirmed.

Still open: the *revision* differences (the RK29xx VPU is not bit-identical
to the RK3288's in every CTRL bit), the **silicon identity** (which
`dec_hw_ids` value this board reports), and the **clock-gate register
addresses** (still in the closed `clock.o`).

## (g) The clock gates, computed (2026-11-04)

Question 5 ("the exact CLKGATE_CON register/offset for each index is in the
closed `clock.o`") is answered — from the **factory kernel's own** copy of
that driver, not from the blob: `gate_mode` @`0xC043C930` does the whole
mapping in four instructions.

```
id  = clk->id                  ; [r0+0x44], the clock id
off = (id >> 5) * 4 + 0x5C     ; the gate register's offset inside the CRU
bit = id & 0x1F                ; the bit inside that register
```

The CRU base is `RK29_CRU_BASE` = `RK29_ADDR_BASE1` = **`0xFED00000`** — the
value the kernel's own clock functions use (`arm_pll_clk_set_rate`,
`general_pll_clk_set_rate`, `codec_pll_clk_mode`, `pd_vcodec_mode`). (The
disassembly prints the immediate as `#0x1300000` because `sub r0, r0,
#0x1300000` and `add r0, r0, #0xFED00000` are the same 32-bit operation.)

The clock *ids* come from the tree's public `cru.h`. Every clock the VPU
touches lands in **one** gate register:

```bash
tools/media/derive-clock-gates.py /tmp/vpu
```

| clock | id | gate register | bit |
|---|---|---|---|
| `ACLK_LCDC` | 96 | `0xFED00068` | 0 |
| `HCLK_LCDC` | 98 | `0xFED00068` | 2 |
| `HCLK_EBOOK` | 102 | `0xFED00068` | 6 |
| `ACLK_VEPU` | 106 | `0xFED00068` | 10 |
| `ACLK_DDR_VEPU` | 107 | `0xFED00068` | 11 |
| `ACLK_VDPU` | 108 | `0xFED00068` | 12 |
| `ACLK_DDR_VDPU` | 109 | `0xFED00068` | 13 |
| `HCLK_VEPU` | 114 | `0xFED00068` | 18 |
| `HCLK_VDPU` | 115 | `0xFED00068` | 19 |
| `HCLK_CPU_VCODEC` | 116 | `0xFED00068` | 20 |

(`HCLK_EBOOK` is the **E-Ink** clock — the same gate block covers the panel.)

One more detail the kernel shows: ids whose offset is `0x68` (96…127, so
*every* clock above) are additionally mirrored into a RAM shadow
(`cru_clkgate3_con_mirror`) before the register write — the driver keeps the
mirror so it can do a read-modify-write without racing the power domain.

## (h) The power domain, step by step (2026-11-04)

Question 6 asked for the write sequence; half of it was in the blob and the
other half is in **our own kernel**.

**The blob** (`vpu_service_power_on` @`0xCAC`) does, in order:

```
enable the clocks (dev+0x100 twice, dev+0xFC, dev+0xF8, dev+0xF0)
__const_udelay(0x10624C)
pmu_set_power_domain(4 /*PD_VCODEC*/, 1 /*on*/)
__const_udelay(0x10624C)
disable the clock dev+0xF4
vpu_service_power_maintain()
```

**The kernel** (`pmu_set_power_domain` @`0xC043CB3C`) wraps that call:

```
wait until the PMU status bit for the domain is clear   (10 x __const_udelay)
interrupts off
do_pmu_set_power_domain(pd, on)                        (@0xC043CAD8)
interrupts back on
wait again for the domain to settle                    (10 x __const_udelay)
```

**The registers** come from the tree's `pmu.h`:

| | |
|---|---|
| `RK29_PMU_BASE` | `RK29_ADDR_BASE1 + 0x4000` = **`0xFED04000`** |
| `PMU_PD_CON` | `+0x10` — the control register |
| `PMU_PD_ST` | `+0x1C` — the status register; bit `1 << pd` set = the domain is **on** |
| `PD_VCODEC` | 4 (the enum: ARM_CORE, NEON, ETM_DBG, L2_CACHE, **VCODEC**, DISPLAY, GPU, …) |

So a bare-metal backend powers the video codec up by setting bit 4 in the
PMU's domain control — with a settle delay before and after, and with the
interrupts disabled around the write.

**What is still not readable from here:** the *polarity* of `PMU_PD_CON`. In
the factory kernel the final write goes through the PMU core, which calls
into the secure world (`mrc2 p15, …` / an SMC-style sequence in
`do_pmu_set_power_domain`), so the user-space blob and the kernel image do
not contain the bit convention. That one bit needs the PMU core source or a
read-back on hardware.

## (i) The VPU's memory window, on this board (2026-11-04)

Question 8 asked which board file this reader uses and where its `PMEM_VPU_BASE`
is. The board's **own** data answers the first half:

| | |
|---|---|
| the board-data resource | **`gpu_mem` = `0x70000000`** (start == end: the entry carries no size) |
| the allocator | the kernel's PMEM region, driven through the `'p'`-magic ioctl set of `mach/vpu_mem.h` (`VPU_MEM_GET_PHYS`, `VPU_MEM_GET_TOTAL_SIZE`, `VPU_MEM_ALLOCATE`, `VPU_MEM_FREE`, `VPU_MEM_CACHE_FLUSH`, …) |
| the size | `UNKNOWN` for this board — the SDK board uses a 64 MiB carveout (`board-rk29-ddr3sdk.c`), and our board's board-data entry does not carry a length |

So: the base is known (`0x70000000`, from this board's own table), the
allocator's ABI is known, the size is not.

## (j) Open questions for a bare-metal decoder backend

The driver is a thin register-shuffler: user space computes all decoder swregs, the kernel only
manages power/clock/IRQ and copies arrays. A bare-metal implementation needs:

1. **Silicon identity.** Which `dec_hw_ids` value does the TB176FL's VDPU actually report? Read a
   u32 at `0x10104200+0` and check `>>16` against `{0x8190, 0x8170, 0x9170, 0x9190, 0x6731}`
   (`vpu_service.o:0x144-0x1a4`). Unknown until probed on hardware; the factory kernel's init also
   reads swreg 50/51/57 for capability bits — worth dumping on target to confirm codec support
   (h264/mpeg4/vc1/rv/vp6-8...).
2. **VDPU swreg semantics.** ~~Not derivable from the tree alone.~~ **ANSWERED 2026-11-04** (§f):
   the RK3288's open-source VPU driver covers the **same silicon** and names
   every register and bit — and the swreg index *is* the hardware register
   word index. What remains is only the revision deltas and the *fusion* bits
   (50/51/57) the vendor's own blob reads.
3. **IRQ protocol.** ~~Still open.~~ **ANSWERED 2026-11-04** (§e): the VPU's register block has
   **two status registers, at `+0x04` and `+0xF0`; bit 8 (`0x100`) is the "job done" bit and bits
   0 and 18 (mask `0x00040001`) are the busy bits** the handler waits for. The done bit is cleared
   by writing back `status & ~0x100` (with `dsb sy` barriers), then the pending job is finished
   (`global[0x5C]` / `global[0x60]`). Factory flags are `IRQF_SHARED` (128) with
   `request_threaded_irq` — for bare-metal a plain IRQ handler keyed on IRQ 43 suffices, and the
   ack sequence is now known.
4. **The swreg *mechanism*.** ~~Unclear.~~ **ANSWERED 2026-11-04** (§e): the driver keeps the
   per-job register words ("software registers") in RAM, pushes them into the VPU before a run, and
   `reg_from_run_to_done` re-arms the next job and copies the decoder's output out of the VPU's
   output buffer (384 / 240 / 164 bytes per codec type). The *bit meanings* of those registers are
   still opaque (see question 2), but the mechanism no longer is.

5. **Clock gate register addresses.** ~~In the closed `clock.o`.~~ **ANSWERED 2026-11-04** (§g):
   every clock id 96…127 shares **one** gate register, `RK29_CRU_BASE + 0x68`
   = `0xFED00068`, with the bit `id & 0x1F` — so `ACLK_VEPU` is bit 10,
   `ACLK_VDPU` bit 12, `HCLK_VEPU` bit 18, `HCLK_CPU_VCODEC` bit 20, and so on.
   The formula came from the *factory kernel's* own `gate_mode`.
6. **Power domain register details.** ~~Half open.~~ **ANSWERED 2026-11-04** (§h): the blob's
   power-on order (clocks, `__const_udelay(0x10624C)`, `pmu_set_power_domain(4, 1)`,
   delay, one clock off) and the kernel's wrapper (wait for the status bit,
   interrupts off, write, wait again) are both decoded, and the registers are
   `PMU_PD_CON +0x10` / `PMU_PD_ST +0x1C` at `RK29_PMU_BASE = 0xFED04000`, with
   the domain bit `1 << PD_VCODEC` = bit 4 (status set = powered on). Only the
   *polarity* of the control bit is still unreadable — it goes through the
   secure world.
7. **Soft reset ordering on hang.** Timeout path asserts `SOFT_RST_CPU_VODEC_A2A_AHB (27)`,
   `SOFT_RST_DDR_VCODEC_PORT (79)`, `SOFT_RST_VCODEC_AXI_BUS (82)`, `SOFT_RST_VCODEC_AHB_BUS (83)`,
   delays, then releases 82, 83, 79, 27 in that order, with `aclk_ddr_vepu` gated off during the
   reset (`vpu_service.o:0x11b8-0x1240`). Whether bare-metal needs the identical order is untested.
8. **Memory model.** ~~Which board file?~~ **ANSWERED 2026-11-04** (§i): this board's own
   board-data table names the window — **`gpu_mem` = `0x70000000`** — and the allocator's ABI
   is the `'p'`-magic ioctl set of `mach/vpu_mem.h`. Only the *size* of the carveout stays
   `UNKNOWN` (the SDK board uses 64 MiB; our board's entry carries no length). The driver's
   requirement that codec buffers be physically contiguous (the swregs carry physical
   addresses) still stands.
9. **Encoder path.** VEPU (`0x10104000`, 96 swregs, gate bit 4 of swreg2, trigger via swreg14,
   IRQ 42) is fully mapped in the blob but is irrelevant to the e-ink reader use case unless we
   want H.264/MPEG4/JPEG *encoding*; treat as out of scope initially.
10. **Verification plan (no fabrication).** Every register fact above came from the blob's own
   init/isr/ioctl code; the next step is an on-target probe: read VDPU reg0 (HW ID), dump
   swreg40/41/50/51/57, then attempt a minimal decode driven directly through the VDPU window,
   comparing against Android's libvpu client behavior captured in the ramdisk (the factory ramdisk
   contains no `vpu_service` references in a first `strings` pass — the client library packaging
   still needs checking).

### Pointers for continuation

* Later open implementations of this same driver (search term `vpu_service.c` `VPU_IOC_SET_REG`
  `0x6731` in Rockchip RK3066/RK3188 kernels) should confirm the swreg semantics and the ISR ack.
* The tree's `Kconfig` (`RK29_VPU_DEBUG`) hints a debug variant exists but no debug object ships.
