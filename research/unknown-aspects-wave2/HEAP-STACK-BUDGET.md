# Heap size, stack sizes and instrumentation watermark — Wave 2
# teXet TB-176FL (bare-metal Rust kernel)

Status: **research/analysis note, 2026-11-06**. No firmware source, linker script or
hardware was modified for this note. Confidence labels follow
`research/EVIDENCE-INDEX.md` (`VERIFIED`, `CORROBORATED`, `INFERRED`, `UNKNOWN`).

This note collects the memory-budget facts that are currently split between
`firmware/kernel/src/heap.rs`, the QEMU linker script and the boot trace. Its
purpose is a planning/audit document, not a source change.

## 1. Quick reference

| Quantity | Value | Unit | Confidence | Source |
|---|---:|---|---|---|
| Rust heap capacity | `16` | MiB | VERIFIED | `firmware/kernel/src/heap.rs` `HEAP_SIZE = 16 * 1024 * 1024` |
| Rust heap bytes | `16,777,216` | bytes | VERIFIED | `heap.rs` constant; link map `HEAP` object size `0x1000000` |
| Heap base alignment | `16` | bytes | VERIFIED | `heap.rs` `#[repr(align(16))]` `AlignedHeap` |
| Maximum served alignment | `16` | bytes | VERIFIED | `heap.rs` `MAX_ALIGN` |
| Measured boot-path peak | `5,086,984` | bytes | VERIFIED (statement in code) | `heap.rs` doc comment; printed by `trace::boot_trace` as `heap used` |
| Known instrumentation watermark | `6.4` | MiB | ADOPTED/planning value | supplied for this budget; `~6,710,886` bytes |
| Heap reserve above watermark | `9.6` | MiB | DERIVED | `16 MiB - 6.4 MiB` |
| Measured utilisation | `30.3` | percent | DERIVED | `5,086,984 / 16,777,216` |
| Watermark utilisation | `40.0` | percent | DERIVED | `6,710,886 / 16,777,216` |
| Verification stack size | `65,536` | bytes (64 KiB) | VERIFIED | `firmware/kernel/linker/qemu.ld` `_stack_size = 0x10000` |
| `.bss` including heap | `0x1,000,004` | bytes | VERIFIED from build map | `firmware/kernel/target/tb176fl-kernel.map` `.bss` |
| Reset stack symbol | `__stack_top` | — | VERIFIED | `qemu.ld`, `main.rs` trampoline (`ldr sp, =__stack_top`) |

## 2. Heap

### 2.1 What exists

File: `firmware/kernel/src/heap.rs`.

The kernel heap is a single static bump allocator over an aligned static array in
`.bss`:

- `HEAP_SIZE: usize = 16 * 1024 * 1024` — 16 MiB.
- Storage: `static mut HEAP: AlignedHeap`, where `AlignedHeap` is
  `#[repr(align(16))] [u8; HEAP_SIZE]`.
- Allocator: `BumpAllocator: GlobalAlloc`, CAS-loop bump pointer (`HEAP_USED`).
- `dealloc` is intentionally a no-op; the heap is reclaimed only by reboot.
- `heap_used() -> usize` exposes the monotonic counter.
- `MAX_ALIGN = 16`; larger alignment requests return null instead of a
  misaligned pointer.
- The allocator is active only in the firmware binary path
  (`#[cfg(not(test))] #[global_allocator]`). Host tests exercise `BumpAllocator`
  directly because a second global allocator would be a duplicate.

Properties that matter for budgeting:

- The whole 16 MiB lives in `.bss` and is zeroed by the startup path, so it is
  part of the *RAM footprint* from the moment `.bss` is initialised.
- The counter never decreases, so for this allocator the current `heap_used()`
  **is** the lifetime high-water mark.
- There is no free, no splitting and no metadata per allocation beyond
  alignment padding. Padding is the only overhead.
- A request that cannot fit (`end > HEAP_SIZE`) or needs unsupported alignment
  is refused with null; callers must handle allocation failure.

### 2.2 Evidence and measured watermark

The heap doc comment states that the whole boot path — QEMU/simulator milestone
at panel geometry, panel milestone at panel geometry and a rendered page of text —
uses **`5,086,984` bytes**, i.e. about `4.85 MiB`. That figure is the
instrumentation value at the end of boot.

The boot path reports it through `trace::boot_trace`:

- output line: `heap used: {heap_used} bytes`
- called with `heap::heap_used()` after the reader, display and panel probes have
  run (`firmware/kernel/src/main.rs`, boot step 9).
- `HEAP_SIZE_LABEL` records `heap=16M,alloc=ok` in the `MemoryReady` milestone.

So the measured Rust-heap watermark for the QEMU/panel milestone is
**4.85 MiB**, and the report is taken after the heavy paths, not before them.

### 2.3 Known safety watermark and reserve

In addition to the measured value above, this budget adopts a **known
instrumentation watermark of 6.4 MiB** (`~6,710,886` bytes; not an integer
number of bytes). This is the safety watermark used for planning; it is higher
than the currently measured 4.85 MiB path.

Against the 16 MiB heap:

- measured 4.85 MiB uses about **30.3 percent** of the heap;
- the 6.4 MiB watermark uses about **40.0 percent**;
- remaining headroom after the 6.4 MiB watermark is about **9.6 MiB**.

The 16 MiB heap is therefore not a tight fit at either watermark, but the margin
is the point: the panel path needs frame, residual image, source window, packing
buffer and refresh-path copies, and EBC drive codes are one byte per source word
per phase (`120,000` bytes per phase, ten phases at working temperature). A
smaller heap would risk the first real refresh.

### 2.4 What the heap pays for

From the heap documentation and display path. These are working-set contributors,
not a single allocation ledger, because the bump allocator does not assign owners:

- compositor frame at panel geometry;
- panel residual image;
- source window;
- driver packing buffer;
- frame copies on the refresh path;
- EBC drive codes: one byte per source word per phase;
- document reader, text layout, rasteriser and parse buffers used by the
  rendered test page.

The allocator has no ownership metadata, so this note cannot attribute bytes per
subsystem. If attribution is needed, add sized/probe accounting around each
subsystem before increasing `HEAP_SIZE`.

## 3. Stack

### 3.1 Verification target stack

File: `firmware/kernel/linker/qemu.ld`.

The QEMU linker script defines one main stack:

```
_stack_size = 0x10000;   /* 64 KiB */
```

- Location: `.stack (NOLOAD)`, aligned to 8 bytes.
- Symbols: `__stack_start`, `__stack_top`.
- Startup: `Reset` loads `sp = __stack_top` before calling `rust_boot_main`;
  QEMU's ELF loader and hardware both end on the same code path from there.
- Runtime use: all ordinary calls, UART writes, compositor work and allocation
  tests use this one stack.
- Alignment: 8 bytes.

The build map confirms the stack placement:

- `.text`: `0xB274` bytes (~44.6 KiB).
- `.data`: empty.
- `.bss`: `0x1,000,004` bytes, dominated by the 16 MiB heap.
- `.stack`: `0x10,000` bytes.
- `__stack_top`: `0x105,758` bytes in the linked image's VA (`~1.05 MiB`).

The stack is therefore a 64 KiB region immediately after `.bss`, and its full
committed size is reserved from reset onward.

### 3.2 Real hardware / device target

For the real RK2906 target there is **no Rust linker script in this tree**. The
`rk2918` feature is provisional and disabled by default, and the docstring says
the board stack is not configured here. This note therefore does not claim a
device stack bound.

For the factory Linux kernel that the hardware actually runs (2.6.32.27),
memory is not managed by this Rust budget at all: DRAM is 256 MiB, with at
least the following fixed windows:

- kernel image: ~5.34 MiB raw ARM Image, loaded at `0x60408000`;
- ATAG: `0x60000800`;
- initrd: `0x62000000`, 8 MiB;
- EBC waveform/LUT buffer: `0x6BE00000`, 1 MiB;
- E-Ink panel framebuffer (`win1 buf`): `0x6BF00000`, 9 MiB;
- VPU/GPU reserved base: `gpu_mem = 0x70000000` (size UNKNOWN);
- SDRAM tail `0x6C800000..0x6FFFFFFF`: unnamed/free until board-data evidence.

Any future Rust port to the board must place its heap and stacks outside these
fixed windows, or after the heap model has been redesigned for SDRAM rather than
the QEMU target. That placement is not solved here.

### 3.3 Stack risks

Observed from source, not measurements:

- Only one stack exists. There are no IRQ, FIQ, abort, undefined-instruction
  or scheduler task stacks, because the kernel does not yet set up exception
  stack banking beyond the reset SP. An exception therefore reuses whatever
  stack was current.
- There is no stack canary, paint/guard value, or high-water tracking for the
  stack. Overflow is a silent vector-table fault with no report, as the linker
  comment notes.
- `MAX_ALIGN = 16` applies to the *heap*. Stack alignment from the linker is
  8 bytes, which is sufficient for `u64`/double on this target but below the
  heap's 16-byte alignment.
- `_stack_size` is generous relative to observed C/Rust recursion depth, but
  the compositor and rasteriser do recurse several frames; it should be retained
  unless a profiled measurement replaces it.

## 4. Instrumentation watermark semantics

What counts as the "instrumentation watermark" in this repository today:

1. `heap_used()` is the only numeric memory instrumentation exported by the
   heap.
2. The bump allocator never frees, so its counter is the lifetime maximum heap
   consumption by construction.
3. `boot_trace()` emits `heap used: {heap_used} bytes` as the second line of the
   boot report, after the heavy probes have run.
4. The `MEMORY_READY` milestone records `heap=16M,alloc=ok`, distinguishing
   "allocator exists" from "allocation succeeded".
5. `MilestoneSink`/`CollectingSink` (`crates/diagnostics`) are allocation-free
   by ADR-0005: at most 16 records, fixed-size, so the milestone instrumentation
   itself cannot consume heap or mask an allocator failure.

What this instrumentation does **not** provide:

- no per-allocation, per-subsystem or time-series data;
- no low-water/remaining-headroom value, although it is trivially derivable;
- no max-request or failed-allocation counter;
- no stack high-water mark at all;
- the reported value is the state *after* the full boot path, not the worst
  intermediate peak, although for a bump allocator the post-path value is the
  maximum to that point.

The "known instrumentation watermark" used in §1/§2.3 is therefore a planning
value layered on top of the code's finer-grained `heap used` report. If a
stricter gate is required, track `heap_used()` after each milestone and retain
the largest value plus allocation-failure counts.

## 5. Budget guidance

- Keep `HEAP_SIZE` at 16 MiB unless a measured, larger watermark or a new
  frame-buffer scheme requires more. The panel's drive codes alone need
  `120,000` bytes per phase.
- Treat 6.4 MiB as the planning watermark and preserve at least roughly
  9.6 MiB headroom on top of it.
- Do not reduce the 64 KiB verification stack until stack-depth data exists;
  add a stack paint/guard before changing it.
- Before changing either constant, rerun `cargo test` for the touched crates
  (`texet-kernel` heap tests) and the QEMU smoke test.
- On real hardware, validate against the fixed DRAM windows before using any of
  these QEMU-target figures.

## 6. Open gaps

- No device linker script or hardware stack layout for the Rust port.
- No stack high-water instrumentation.
- No heap ownership attribution.
- No recorded intermediate heap peaks across milestones.
- The position and size of the VPU/GPU carveout remain UNKNOWN.
- The `.bss` heap dominates RAM use in the verification build; lazy/static
  sizing options have not been evaluated.

## 7. Source anchors

- `firmware/kernel/src/heap.rs` — `HEAP_SIZE`, `MAX_ALIGN`, `AlignedHeap`,
  `BumpAllocator`, `HEAP_USED`, `heap_used()`, measured 5,086,984 bytes.
- `firmware/kernel/src/main.rs` — `rust_boot_main()`, `MemoryReady`,
  `HEAP_SIZE_LABEL`, `trace::boot_trace(..., heap::heap_used(), ...)`.
- `firmware/kernel/src/trace.rs` — `boot_trace()`, `heap used: {heap_used} bytes`,
  `BOOT_OK`.
- `firmware/kernel/linker/qemu.ld` — `_stack_size = 0x10000`, `.stack`,
  `__stack_start`, `__stack_top`.
- `firmware/kernel/src/lib.rs` — `heap` module exposed for host tests.
- `firmware/kernel/target/tb176fl-kernel.map` — observed section sizes
  (`.text` `0xB274`, `.bss` `0x1000004`, `.stack` `0x10000`).
- `crates/diagnostics/src/lib.rs` and `docs/adr/0005-boot-diagnostics-that-never-allocate.md`
  — allocation-free diagnostics and 16-record sink.
- `research/unknown-aspects/KERNEL-MEMORYMAP-DEEP.md` and
  `docs/hardware/MEMORY-MAP.md` — factory DRAM, initrd, EBC, VPU and NAND
  reservations.
