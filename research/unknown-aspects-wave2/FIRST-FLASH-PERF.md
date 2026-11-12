# First-Flash Performance and Memory Budget

Scope: research only. No source code was changed. This note pins the memory
and latency budget for the **first E-Ink full refresh after boot** ("first
flash") on the teXet TB-176FL, using the values already verified elsewhere:
256 MiB RAM, a 600×800 4 bpp panel, a 64 KiB kernel stack and a 16 MiB
kernel heap.

Related files:
- `firmware/kernel/src/heap.rs` (`HEAP_SIZE = 16 * 1024 * 1024`; 5 086 984 bytes measured over boot + render + refresh)
- `firmware/kernel/linker/qemu.ld` (`_stack_size = 0x10000`, 64KiB stack)
- `research/hardware/MEMORY-MAP.md` (DRAM 256 MiB @ `0x60000000`)
- `research/hardware/BOARD-DATA-RESOURCES.md` (`win1 buf` 9 MiB, `ebc buf` 1 MiB)
- `research/eink/EBC-REFRESH-SEQUENCE.md` (600×800, 10 phases at 22 °C, 1.2 MB codes)
- `docs/architecture/SYSTEM-DESIGN.md` (240 000 bytes/frame at 4 bpp)

## 1. Hardware constants

| Constant | Value | Notes |
|---|---:|---|
| DRAM | 256 MiB (256MiB RAM) | Verified part: WINS 256 MiB DDR3 @ `0x60000000`. Budget conservatively against the full 256 MiB; bare metal has no OS tax. |
| Panel geometry | 600 × 800, portrait | Factory `set_epd_info`: 0x258 = 600, 0x320 = 800. |
| Panel depth | 4 bpp (600×800 4bpp) | Greyscale E-Ink. One frame = 600·800·4/8 = 240 000 B = 234.4 KiB. |
| Source words | 120 000 (600·800/4) | One 4-pixel word per compositor cell. |
| Full-refresh phases @ 22 °C | 10 | Waveform path 1/default at 22 °C. |
| Drive codes @ 10 phases | 1.2 MiB | 120 000 B × 10 phases, reset per phase boundary. |
| Kernel stack | 64 KiB (stack 64KiB) | `_stack_size = 0x10000`. Covers compositor/rasteriser a few frames deep; no growth guard on bare metal. |
| Kernel heap | 16 MiB (heap 16MiB) | `HEAP_SIZE = 16·1024·1024`, bump allocator, no free, reset by reboot only. |

## 2. Memory budget for a first flash

Target: the first full refresh must complete without exceeding **16 MiB of heap**
and without growing the 64 KiB stack, on a board with 256 MiB total RAM.

| Bucket | Size | Rationale |
|---|---:|---|
| `win1 buf` (panel framebuffer window) | 9 MiB | Factory board-data: `0x6BF00000..0x6C7FFFFF` (one display, `win0 buf` absent). |
| `ebc buf` (waveform/LUT) | 1 MiB | Factory `WAV_ADDR` `0x6BE00000..0x6BEFFFFF`. |
| Kernel heap (working set) | ≤ 16 MiB | Measured 5 086 984 B for boot + simulated render + real refresh at panel geometry. |
| Frame (4 bpp) | 240 KiB | Live compositor frame. |
| Residual/previous frame | 240 KiB | Ghosting model and dirty compare. |
| Source window | 240 KiB | Greys into the EBC. |
| Drive codes (10 phases) | 1.2 MiB | EBC image buffer slice set. |
| Packing/transient buffer | ≤ 120 KiB | One source row/word block. |
| Stack | 64 KiB | Fixed, no guard page. |
| Kernel image + vectors + bss | ~80 KiB + margin | QEMU ELF 80 024 B; real image larger. |
| Hand-wave margin (VPU/GPU reserved) | UNKNOWN | `gpu_mem` base `0x70000000`, size unverified; leave uncommitted above that. |

Approximate first-flash peak on the heap: **~3.2 MiB** of the 16 MiB heap,
leaving ~12.8 MiB of headroom for document parsing, fonts, and a page cache.
If a future change needs more than 16 MiB, it must raise `HEAP_SIZE` and
re-run the QEMU smoke; the allocator is a bump allocator with no free, so
peak, not average, is what matters.

## 3. Performance budget for a first flash

Measured (QEMU, Cortex-A8-class, release build, real compositor + real
`Rk29Panel` driver at 600×800):

- Host-side pipeline (greys → source window → phase table → drive codes →
  EBC buffer, 10 phases): **~200 ms**.
- Panel reports `codes=1200000/10ph` for a full refresh.

Budget targets for the real board (first flash end to end):

| Stage | Budget | Basis |
|---|---:|---|
| Boot to first runnable kernel | ≤ 100 ms | UART milestones; no storage I/O on the first pass. |
| Compositor build + first page layout | ≤ 100 ms | Text path only; image decoding is deferred (M3+). |
| Host-side drive-code generation | ≤ 300 ms | 1.5× the 200 ms QEMU measurement, conservative for a board without QEMU's speed. |
| Panel waveform settle (10 phases) | ≤ 1.5 s | E-Ink physical full-refresh time; not CPU bound. |
| **Total first flash** | **≤ 2 s** | From reset to a stable readable page. |

If the compute stages alone exceed 300 ms on hardware, the lever is the
phase count (temperature-dependent: 10 phases at 22 °C; colder bands run up
to 101 phases) rather than panel redraw tricks. Partial refresh is out of
scope for the *first* flash.

## 4. Acceptance criteria

1. First boot prints `TB176FL_BOOT_OK` and reaches the display milestone
   with `changed > 0` at 600×800.
2. `heap_used()` after the first flash stays below 16 MiB with margin; the
   measured run is 5 086 984 B and must not regress past 12 MiB without an
   explicit `HEAP_SIZE` bump.
3. Stack stays within 64 KiB: no recursion grows beyond the compositor's few
   frames; the smoke test must not fault into the vector table.
4. `codes == panel_words × phases` for the first flash (120 000 × 10 at
   22 °C), asserted in `scripts/run-qemu-smoke.sh`.
5. No code change is made by this document; it records budget only.

## 5. Limits / risks

- DRAM total (256 MiB) is verified by part number; the reserved tail
  (`0x6C800000..0x6FFFFFFF`) and VPU size are still unverified on this
  board, so budgets above are ceilings, not licences to spend.
- Phase count rises steeply in cold temperature bands; a "first flash" on a
  cold device may run tens of phases and breach the 2 s target even if the
  CPU stages do not.
- The 64 KiB stack has no guard page on bare metal; an overflow manifests as
  a fault with no diagnostic unless the vector handler is in place (E-134).
- Heap is a bump allocator with no free; any long-running reader loop will
  need a real allocator before it can rely on this budget for later flashes.
