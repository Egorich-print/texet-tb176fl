# Goose Feasibility — teXet TB-176FL

Consolidates `research/goose/GOOSE-FEASIBILITY.md`, `GOOSE-COMMAND-LOG.md`, and ADR 0008.

## Build status (host)

Goose **builds** on macOS ARM64 (Apple clang 21), no external deps missing. License Apache-2.0.
Command log:

1. `git clone --depth 1 https://github.com/aardappel/goose.git /tmp/goose-src` → exit 0
2. `cmake -S /tmp/goose-src -B /tmp/goose-src/build -DCMAKE_BUILD_TYPE=Release` → exit 0
3. `cmake --build /tmp/goose-src/build --parallel 4` → exit 0 (built `goose`)
4. `/tmp/goose-src/build/goose --help` → exit 0
5. `/tmp/goose-src/build/goose help c` → exit 0
6. `parser.goose` with `&mut` → exit 1 (syntax error); fixed to `&`; compile → exit 0
   (parser.c, 108 417 bytes)
7. emit runtime → exit 0 (runtime.c, 193 462 bytes)
8. standalone compile → exit 0 (parser_standalone.c)
9. `clang --target=armv7-none-eabi -c parser_standalone.c` → **exit 1**
   (`'string.h' file not found`, plus many OS headers: cpuid, pthread, mach-o, sys/mman)

## Outcome: ARM32 cross-compile FAILED

Generated C uses Goose's own data stacks (not malloc per value), but the runtime assumes a hosted OS:
full libc + pthread, mmap, signals, files. The generated runtime is **not freestanding** and cannot be
compiled for `armv7-none-eabi` bare metal. Memory model allocates stacks via the OS. The Goose kernel
is also bigger than the equivalent Rust free-standing parser.

## FFI

Generated functions end in `_g` with Goose's data-stack calling convention; direct Rust `extern "C"`
is possible only for scalar/slice params after `gs_rt_init`. Full integration needs the runtime.

## Verdict (ADR 0008)

**REJECT for bare-metal kernel modules. HOST-SIDE ONLY for tooling/parsers on the dev host.** Do not
integrate into firmware. Goose stays an isolated experiment; Rust remains the kernel language.

Compatibility note: Apache-2.0 is otherwise licence-compatible, so integration is only blocked on the
hosted-runtime assumption, not licensing.

Cross-ref: `docs/architecture/` ADR 0008, `docs/development/BUILD.md`.

## Why reject rather than adapt

Adapting the runtime to freestanding (no libc, no pthread) would dwarf the benefit: Goose's value
is its parsing DSL on the dev host, and the kernel already has a working parser strategy in Rust.
Reusing the parser on host (tooling) is fine because host has a full OS.

## Status of the skeleton

`goose/ffi/lib.rs` (if present) remains a skeleton; do not wire it into firmware. Keep generated
parser.c as evidence only. ADR 0008 governs.

## Cross-ref

- `docs/development/BUILD.md`
- `docs/adr/0008-goose-isolated-as-experiment-rust-remains-kernel-language.md`

Note: Goose measurements are desktop (macOS ARM64), not Cortex-A8.
License: Goose Apache-2.0; runtime under same license.
