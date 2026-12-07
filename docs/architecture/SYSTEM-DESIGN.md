# System Design — teXet TB-176FL

This document describes the implementation that actually exists in this
repository. It is not an aspirational architecture: every section names the
file, function, crate or linker symbol that realises it, and every claim
about hardware behaviour is labelled `qemu-verified`, `compile-only` or
`hardware-required`.

## 1. Layering

The firmware is organised into four strata. Dependencies only flow downward.

1. **Hardware mechanism** — MMIO register access, exception vectors, reset.
   Lives in `firmware/kernel`, only inside feature-gated board modules.
   Currently almost empty: only the PL011 UART is exercised, and only under
   QEMU.
2. **Policy / drivers** — board-specific driver glue and scheduler policy.
   The compositor owns policy here. The **E-Ink driver exists**
   (`firmware/drivers/src/lib.rs`, `Rk29Panel`, writing the factory's own
   fourteen register writes) and is exercised through a recording HAL; the
   touch, Wi-Fi and NAND drivers do not exist yet.
3. **Algorithm / domain** — framebuffers, dirty regions, schedulers,
   document IR, text layout, media API, network tiling. These crates are
   pure, host-testable functions; none of them touches MMIO.
4. **Application** — `apps/simulator-cli`, and (future) the device UI. It
   draws into `Surface` objects and calls `Compositor::draw` / `refresh`.

The desktop companion (`apps/desktop-companion`) is outside this stack: it
may call the domain crates through Tauri commands, but firmware code never
imports it.

## 2. Boot path — assembly reset trampoline

File: `firmware/kernel/src/main.rs`, section `Startup`.

The reset trampoline is written in inline assembly (`core::arch::global_asm!`)
because a Rust prologue uses the stack, and at reset the stack pointer is
not trustworthy. Two environments must behave identically:

* on real ARMv7 hardware the CPU loads SP from word 0 of the vector table;
* under QEMU the ELF loader jumps straight to the entry point and leaves SP
  unset.

The trampoline is:

```text
section .text.boot, "ax"
.global _start
.global Reset
_start:
Reset:
    ldr sp, =__stack_top
    b   rust_boot_main
```

From `rust_boot_main()` onward all code runs with a valid stack. The first
two actions are `zero_bss()` and `copy_data()`, which use the linker
symbols `__bss_start`/`__bss_end` and `__data_start`/`__data_end` /
`__data_load`. No heap is ever created; the kernel is intentionally
no-alloc (`#![no_std]`, `#![no_main]`, panic abort in `Cargo.toml`).

## 3. Linker-script vector table

File: `firmware/kernel/linker/qemu.ld`, section `.vector_table`.

The table is placed at `ORIGIN(RAM)` = `0x00000000` and holds 16 words
(ARMv7-A vector slots). Slot 0 is the reset vector:

```text
LONG(Reset)       /* 0x00 reset */
LONG(Vector01)    /* 0x04 undefined instruction */
LONG(Vector02)    /* 0x08 software interrupt */
LONG(Vector03)    /* 0x0C prefetch abort */
LONG(Vector04)    /* 0x10 data abort */
LONG(Vector05)    /* 0x14 reserved */
LONG(Vector06)    /* 0x18 IRQ */
LONG(Vector07)    /* 0x1C FIQ */
LONG(Vector08)    /* 0x20 reserved */
LONG(Vector09)    /* 0x24 reserved */
LONG(Vector10)    /* 0x28 reserved */
LONG(Vector11)    /* 0x2C reserved */
LONG(Vector12)    /* 0x30 reserved */
LONG(Vector13)    /* 0x34 reserved */
LONG(Vector14)    /* 0x38 reserved */
LONG(Vector15)    /* 0x3C reserved */
```

QEMU target: `realview-pb-a8`, 128 MiB RAM. The real board's SDRAM base
differs (`0x60000000`) and is **not** configured here — that layout is
deferred until the device exists.

## 4. Sixteen distinct vector handlers

File: `firmware/kernel/src/main.rs`, macro `vec_handler!`.

Each slot gets its own `extern "C"` symbol (`Vector01` … `Vector15`) so a
fault names itself on the console. A single shared handler would have to
reconstruct the vector number from stacked state, which hides bring-up
failures. `Vector00` is not synthesised separately because slot 0 is the
reset vector, consumed by the trampoline.

```rust
macro_rules! vec_handler {
    ($name:ident, $idx:literal) => {
        #[unsafe(no_mangle)]
        pub extern "C" fn $name() -> ! {
            LAST_EXCEPTION.store($idx, Ordering::Relaxed);
            write_line(concat!("EXCEPTION vec=", $idx));
            halt()
        }
    };
}
```

`LAST_EXCEPTION: AtomicU32` records which vector fired. `halt()` spins
forever so the console keeps its last message.

## 5. PL011 initialisation

File: `firmware/kernel/src/uart.rs`, `Pl011Uart`.

The verification console is the ARM PrimeCell PL011 at `0x1000_9000`,
verified by running the kernel under QEMU cross-checked with QEMU's memory
tree. A PL011 comes out of reset disabled and silently discards writes to
its data register, so `init()` is mandatory before any output.

Register offsets: DR 0x000, FR 0x018, IBRD 0x024, FBRD 0x028, LCRH 0x02c,
CR 0x030, ICR 0x044.

Sequence in `init()`:

1. `ICR = 0x7FF` — mask/clear pending interrupts.
2. `IBRD = 13`, `FBRD = 1` — 115200 baud from a 24 MHz input clock
   (24e6 / (16 * 115200) ≈ 13.02).
3. `LCRH = 0x60` — 8 bits, no parity, one stop bit, FIFO disabled.
4. `CR = UARTEN | TXE | RXE` — enable UART, transmitter, receiver.

`write_byte()` waits while `FR & TXFF != 0`, then writes DR. `read_byte()`
returns `None` while `FR & RXFE != 0`.

`Rk2918Uart` is the provisional alternative (`BASE = 0x1100_0000` from
public docs, **not** recovered from the teXet image), compiled only under
the `rk2918` feature, which is off by default.

## 6. Boot milestone sequence

Files: `crates/diagnostics/src/lib.rs`, `firmware/kernel/src/main.rs`.

The milestone protocol never allocates: `CollectingSink` holds at most
`MAX_RECORDS = 16` fixed-size records, and `Milestone` is a `Copy` enum.
`BootLog::mark()` records `{milestone, detail: Option<&'static str>}`.

The kernel emits, in this order (verified by `scripts/run-qemu-smoke.sh`):

```text
[00] BOOT_ENTER qemu:realview-pb-a8
[01] STACK_READY sp=__stack_top
[02] BSS_READY bss+data=ok
[03] EXCEPTIONS_READY vectors=16
[04] MMIO_READY uart=ok
[05] TIMER_READY pending
[06] MEMORY_READY no-heap
[07] STORAGE_PROBE skipped
[08] DISPLAY_PROBE skipped
[09] INPUT_PROBE skipped
[10] NETWORK_PROBE skipped
[11] UI_READY boot-complete
TB176FL_BOOT_OK
```

`Milestone` variants: `BootEnter, StackReady, BssReady, ExceptionsReady,
MmioReady, TimerReady, MemoryReady, StorageProbe, DisplayProbe, InputProbe,
NetworkProbe, UiReady`. `render_trace` writes them through the same
`core::fmt::Write` adapter.

The smoke script greps for all 12 names in order and the `TB176FL_BOOT_OK`
sentinel; a missing or reordered milestone fails CI. Conversely the
milestones labelled `skipped`/`pending` are honest about what is not
implemented.

## 7. E-Ink compositor: diff → schedule → commit

Files: `crates/eink-compositor/src/lib.rs`, `crates/eink-core/src/lib.rs`.

The compositor owns one framebuffer (`Frame`), a `PanelState`, a
`RefreshScheduler`, a `PanelBackend` and a `DirtyRegions` accumulator.

Normal update path:

1. **Draw** — application code calls `draw(&Surface)` (copies pixels into
   the framebuffer and marks the covered rectangle dirty) or `fill_rect`.
   `invalidate()` marks a rectangle dirty without changing pixels.
2. **Plan** — `plan(intent)` asks `scheduler.plan(&panel, &frame, intent,
   clock_ms)` for a `RefreshPlan` (mode, region, waveform profile, changed
   pixels, driven pixels, estimated ms). Mode is one of `Full`, `Partial`,
   `FastMono`; waveform one of the profiles carried by `SchedulerPolicy`.
3. **Refresh** — `refresh(intent)` executes `backend.refresh(&frame, &plan)`.
   The backend must drive exactly `plan.region`.
4. **Commit** — on success
   `scheduler.commit(&mut panel, &frame, &plan, clock_ms)` updates panel
   state, then `pending` is cleared and stats accrue.

`CompositorStats` counts refreshes, full/partial/fast counts, changed vs
driven pixels and estimated ms. The clock is a caller-advanced monotonic
counter (`tick(delta_ms)`); the compositor performs no timekeeping of its
own.

The `PanelBackend` trait is the hardware seam:

```rust
pub trait PanelBackend {
    fn refresh(&mut self, frame: &Frame, plan: &RefreshPlan)
        -> Result<(), BackendError>;
    fn dims(&self) -> Dimensions;
    fn name(&self) -> &str;
}
```

Two backends exist: the host simulator (`eink-simulator`) and recording stubs
in tests. The board driver exists in `firmware/drivers` (`Rk29Panel`, the
factory's register sequence) and is exercised through a recording HAL; **no
panel has been driven on hardware yet** (VCOM rail, `docs/KNOWN-LIMITATIONS.md`
§1). This is ADR-0002.

## 8. Ghosting model

File: `crates/eink-simulator/src/lib.rs`, `GhostingModel`.

The simulator models residual image with three hand-tuned coefficients:
`partial_residue`, `fast_residue`, `full_residue`. These govern how much of
the previous frame bleeds into a partial or fast refresh; a full refresh
clears the residue. The timing is one placeholder (`full_refresh_ms = 1200`),
**shaped by the phase counts the plan actually runs** — on this board the full
and the partial refresh read the same waveform row, so they cost the same,
and the fast monochrome pass costs its ten phases (`E-303`). The absolute is
of the order of magnitude for this panel class — it is **not** a measurement
of the teXet panel (`docs/KNOWN-LIMITATIONS.md`, §4). The simulator also
exports `to_pgm` / `to_ascii` for inspection and `blank_frame`.

## 9. Two document models

File: `crates/document-core/src/lib.rs`.

`Document` (reflowable `DocumentIR`): title, list of `Block` (paragraph,
heading, list, code, rule). `Block` carries text with `Span`s (plain,
strong, emphasis, code, link). `char_count()` and `to_plain_text()` are
provided. This IR is the input to the layout engine.

`FixedDocument`: paginated output (`FixedPage`) with `FixedContent`, a
`PositionedRun` list (text runs at absolute positions), and a page count.
It is the output of layout, not the input of parsing.

`DocumentModel` enum distinguishes the two (`Reflowable` / `Fixed`); `title()`
is implemented for both. `Renderer` is a trait over a document producing
`RenderedPage` (draw ops) for paint. `ParseError` covers invalid input,
structural limits, unexpected EOF and recognised-but-unsupported features
(`ParseError::Unsupported`); it is not a statement that a whole format is
unsupported.

Formats supported: TXT, Markdown, EPUB, FB2, DOCX, ODT, JSON, CSV, PNG, JPEG. The core supports reflowable text and fixed-layout images. This split is ADR-0003.

`text-layout` provides line breaking and pagination; `DocumentIR` width
constraints feed a simpler `TextMeasurer` interface.

## 10. Media seam

File: `crates/media-core/src/lib.rs`.

Media is defined as an API that is deliberately independent of any decoder:

* `Codec` enum (image/video codecs supported in principle).
* `DecoderBackend` trait — the hardware/software/mock seam.
* `MockDecoder` is the current implementation.
* `CompressedChunk` → `DecodedFrame` with `to_gray4()`, `scale()`,
  `to_gray_tones()`.
* `PlaybackPolicy` defaults are pessimistic (2 fps, frame dropping, 400 ms
  minimum panel interval) to honour the E-Ink refresh budget.
* `MediaError` variants.

No decoder is implemented. Hardware decode via the Rockchip VPU is unverified
(`research/media/H264-VPU.md`); software AV1/H.264 on a single Cortex-A8 is
not assumed to be feasible (see `research/media/AV1-FEASIBILITY.md`). This
seam is ADR-0004.

## 11. Streaming protocol and tiling

Files: `crates/streaming-protocol/src/lib.rs`, `crates/network-core/src/lib.rs`.

The companion rendering path carries framebuffer updates over a byte-level
wire format:

* `MsgType` (with `from_u8`), `Frame` with `encode`/`decode`,
  `Rect` (x,y,w,h) with `encode_rect`/`decode_rect`/`validate_rect`.
* `ProtocolError` for malformed frames.

A full 600×800 frame at 4 bits per pixel is 240 KiB:

    600 * 800 * 4 / 8 = 240 000 bytes = 234.375 KiB (~240 KiB).

That exceeds the per-message payload budget, so frames must be **tiled**.
`network-core` provides the tiling primitive: `DisplayCapabilities::new`
stores dimensions and bits-per-pixel; `tile_rect(x,y,w,h)` returns the
list of `Rect`s; `validate_rect` rejects out-of-range rectangles. A
`LoopbackDevice` implements `NetworkDevice` for host testing.

There is **no** TCP/IP stack and **no** Wi-Fi driver yet. `NetworkDevice`,
capacity/tile logic and the protocol are exercised host-side only.

## 12. Host simulation and desktop companion

* `apps/simulator-cli` renders a document through the real pipeline (layout
  → render → compositor → simulated panel) and can dump ASCII panels and
  changed-pixel counts (`--ascii`).
* `eink-simulator` implements `PanelBackend` and the ghosting model, so the
  compositor's refresh path runs unmodified on the host.
* `apps/desktop-companion` is a Tauri v2 + Svelte 5 application that calls
  the domain crates; its `README.md` documents its current state. Tauri's
  WebKit dependencies may be absent on the host. It must never be imported
  by firmware code.

## 13. Cargo workspace layout

`Cargo.toml` (root):

* resolver = "2", default members include crates plus apps (kernel excluded).
* `firmware/kernel` is excluded from the default build; build it separately
  for `armv7a-none-eabihf`.
* `default-features = false` is applied to all domain crates so they stay
  `no_std`-friendly.
* release profile: `opt-level = z`, LTO, single codegen unit, panic abort.

Kernel `.cargo/config.toml`: target `armv7a-none-eabihf`, rustflags set
`-Tfirmware/kernel/linker/qemu.ld`, `target-feature=+vfp3,-neon`.

## 14. Build gates (verified at last pass)

| Gate | Command | Result |
|---|---|---|
| Host build | `cargo build` | pass (1 warning) |
| Host tests | `cargo test` | 734 passed, 0 failed, 1 ignored (2026-12-02) |
| Kernel build | `cargo build --release --target armv7a-none-eabihf` | pass, 80 024-byte ARM ELF |
| QEMU smoke | `scripts/run-qemu-smoke.sh` | PASS, 12/12 milestones, sentinel |

## 15. Known limits (cross-reference)

See `docs/KNOWN-LIMITATIONS.md` for the boundary between `qemu-verified`,
`compile-only` and `hardware-required`. The deferred items (shaping, TCP, VFS, PDF, a font engine) are listed there and are not treated as
done in this document.
