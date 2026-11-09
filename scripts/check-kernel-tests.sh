#!/usr/bin/env bash
# Runs the kernel's own unit tests on the **host**.
#
# # Why this script exists
#
# The kernel is a `no_std` bare-metal binary, and its workspace's
# `.cargo/config.toml` builds it for `armv7a-none-eabihf` — a target with no
# standard library, so `cargo test` there cannot even find `std`.
#
# The kernel's code is therefore split into a **library** (`src/lib.rs`) and
# a **binary** (`src/main.rs`). The library carries everything that can be
# checked without the device — the display path, the heap, the reader, the
# UART and the boot trace — and it is `no_std` for the target but carries
# `std` under `cfg(test)`, so it can be tested on the host.
#
# Only the **library** is tested: the binary holds the entry point, the
# exception vectors and the inline ARM assembly, none of which can be
# compiled for a host that is not an ARM core. The binary is covered by the
# QEMU smoke test, which runs the *real* thing on an emulated Cortex-A8.
#
# The host triple is read from `rustc -vV` rather than hard-coded, so the
# script works on any machine.
set -euo pipefail

cd "$(dirname "$0")/../firmware/kernel"

HOST="$(rustc -vV | sed -n 's/^host: //p')"
if [ -z "$HOST" ]; then
    echo "kernel tests: cannot determine the host triple" >&2
    exit 1
fi

echo "==> kernel unit tests (host: ${HOST})"
cargo test --lib --target "$HOST"

# The kernel is a **separate workspace**, so the repository's root
# `cargo fmt --all --check` never sees it — and the drift that followed from
# that was real: the kernel carried rustfmt violations for several waves
# (five files, seventeen hunks) while the root workspace was clean. The
# policy is "formatted, always"; here it is enforced where the code is.
echo "==> kernel formatting (rustfmt)"
cargo fmt --all --check

# The kernel is its **own workspace**, so the root `cargo clippy --workspace`
# never sees it — and a lint in the *product* code went unnoticed for exactly
# that reason (the `collapsible_if` in `reader.rs` and three findings in the
# binary). The repository's policy is zero warnings, so the kernel is checked
# here: the library on the host, and the bare-metal binary for ARMv7-A — in
# both configurations, because the EBC-window feature is a different code path.
echo "==> kernel clippy (host library + bare-metal binary)"
cargo clippy --lib --target "$HOST" -- -D warnings
cargo clippy --bin tb176fl-kernel --target armv7a-none-eabihf -- -D warnings
cargo clippy --bin tb176fl-kernel --target armv7a-none-eabihf \
    --features ebc-window,qemu -- -D warnings
# The ATAG read path (the board's handover contract) is a third code path:
# `atag-block` alone is the board's address, `atag-block,qemu` the model's
# stand-in. Both must be warning-free.
cargo clippy --bin tb176fl-kernel --target armv7a-none-eabihf \
    --features atag-block -- -D warnings
cargo clippy --bin tb176fl-kernel --target armv7a-none-eabihf \
    --features atag-block,qemu -- -D warnings
# The **board** configuration: the RK29 UART back-end (the console the loader
# leaves configured) together with the ATAG read. This is the build that
# actually runs on the device during the RAM boot, so it is checked like one.
cargo clippy --bin tb176fl-kernel --target armv7a-none-eabihf \
    --features rk2918,atag-block -- -D warnings
# The **board** configuration as the device now runs it: the RK29 console, the
# ATAG read **and** the EBC window. That third feature is what makes the
# kernel read the vendor's waveform container out of the loader's window
# instead of falling back to the synthetic table (`E-210`, `E-237`) — so the
# combination that is flashed is the combination that is linted.
cargo clippy --bin tb176fl-kernel --target armv7a-none-eabihf \
    --features rk2918,ebc-window,atag-block -- -D warnings
