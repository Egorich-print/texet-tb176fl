# Goose feasibility

## Build status
Goose builds on macOS ARM64 (Apple clang 21), no external deps missing. Apache-2.0 license.

## Generated C
Generated C uses Goose own data stacks, not malloc per value; but runtime requires full libc + OS (pthread, mmap, signals, files). Memory model: no conventional heap allocator in generated program logic, but runtime allocates stacks via OS.

## ARM32 cross-compile
FAILED: `clang --target=armv7-none-eabi` cannot find string.h and many OS headers (cpuid, pthread, mach-o, sys/mman). Generated runtime assumes a hosted OS. Not freestanding. Not suitable for bare-metal RK28xx.

## FFI
Generated functions have _g suffix and Goose calling convention with data stacks; direct Rust extern "C" possible only for scalar/slice params after gs_rt_init. Full integration requires runtime. See goose/ffi/lib.rs (skeleton only).

## Comparison
Goose kernel bigger than equivalent Rust freestanding parse; Goose benchmarks are desktop, not Cortex-A8.

## License
Apache-2.0 (Goose). Runtime included under same license. Compatible with our project, but integration would import hosted runtime code.

## Verdict
REJECT for bare-metal kernel modules. HOST-SIDE ONLY for tooling/parsers running on dev host. Do not integrate into firmware.
