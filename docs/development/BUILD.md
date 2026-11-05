# Build — teXet TB-176FL

Consolidates the project's actual build paths. All commands run on the developer machine
(aarch64-apple-darwin); cross-compilation targets armv7a.

## Verified commands and results (2026-10-30)

### Host workspace build

```
$ cargo build
Compiling desktop-companion v0.1.0 ...
Compiling texet-eink-raster v0.1.0 ...
Finished `dev` profile [unoptimized + debuginfo] target(s) in ~3s
warning: variable does not need to be mutable (network-core unused_mut, 1)
EXIT 0
```

### Host test suite

```
$ cargo test
... 56 tests passed, 0 failed (as measured 2026-10-30)
```

Count breakdown (see TESTING.md): common 5, eink-core 8, eink-compositor 3, eink-simulator 3,
eink-raster 5, document-core 2, document-formats 5, text-layout 4, diagnostics 4, media-core 4,
network-core 5, streaming-protocol (agent-delivered) plus doc-tests. Mission-state earlier quoted
49/53; ignore stale numbers; trust current `cargo test`.

### Bare-metal kernel (ARM, cross)

```
$ cd firmware/kernel && cargo build --release --target armv7a-none-eabihf
Finished `release` profile [optimized] target(s) in ...s
# artifact:
/Volumes/.../firmware/kernel/target/armv7a-none-eabihf/release/tb176fl-kernel
size: 80024 bytes, ELF 32-bit LSB executable, ARM, EABI5, statically linked, not stripped
# 13 warnings (2 duplicates) are expected: rk2918 feature is off-by-default / provisional.
```

### QEMU smoke (verification target realview-pb-a8)

```
$ bash scripts/run-qemu-smoke.sh
...
==> PASS: kernel booted, all 12 milestones emitted in order, sentinel present.
    (qemu-verified only. Hardware behaviour is still NOT RUN — HARDWARE REQUIRED.)
```

Milestones 00..11 (BOOT_ENTER → STACK_READY → BSS_READY → EXCEPTIONS_READY → MMIO_READY →
TIMER_READY → MEMORY_READY → STORAGE_PROBE skipped → DISPLAY_PROBE skipped →
INPUT_PROBE skipped → NETWORK_PROBE skipped → UI_READY boot-complete) before `TB176FL_BOOT_OK`.
Smoke targets ARM Cortex-A8 rather than ARM926 (ARMv7 `movw` rejected by older machine).

### Simulator CLI

```
$ cargo run -p simulator-cli -- tests/fixtures/sample.md --format md --ascii --size normal
```

Renders the preview bitmap through the real pipeline (partial refresh, 13 012 changed pixels quoted
inMISSION-state; not re-verified in this doc category beyond successful execution).

### Firmware extractor

```
$ python3 tools/firmware-extract/extract_firmware.py <firmware.img> <output-dir>
# usage: image + outdir required; signature-driven, never executes extracted code
# emits MANIFEST.json, PARTITION-MAP.md, parameter.txt, carved/
```

Re-derives 2 kernels, 2 ramdisks, 2 cpio, ~232 ELF. Do not run against anything but the vendor image.

## Workspace members (per NORTH-STAR)

`common`, `eink-core`, `eink-compositor`, `eink-simulator`, `eink-raster`, `document-core`,
`document-formats`, `text-layout`, `diagnostics`, `media-core`, `network-core`,
`streaming-protocol`, `firmware/kernel`, `apps/simulator-cli`, `apps/desktop-companion` (Tauri 2).

## Known state

- desktop-companion requires Tauri system deps (WebKit); reported missing icon
  `apps/desktop-companion/src-tauri/icons/icon.png` until provided (KNOWN-LIMITATIONS §9).
- `rk2918` feature off by default; compile-only.
- EPUB parser is a stub; networking has no TCP/IP stack.

Cross-ref: `docs/development/TOOLCHAIN.md`, `docs/development/TESTING.md`.

## Firmware portability gate

```bash
scripts/check-firmware-portability.sh
```

Builds every crate on the firmware path — and the kernel, including the
provisional `rk2918` board package — for `armv7a-none-eabihf` with
`no_std`. This is what keeps the hardware-independent core genuinely
hardware-independent: if a crate in `crates/` reaches for `std` or picks up
a host-only dependency, the gate fails.

The host-only tools (`apps/desktop-companion`, `apps/simulator-cli`) are
deliberately excluded from that list — they are `std` programs and must never
be linked into the firmware.
