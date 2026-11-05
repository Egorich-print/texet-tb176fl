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
