#!/usr/bin/env bash
#
# Firmware portability gate.
#
# Builds every crate that is part of the *firmware* path for the bare-metal
# ARMv7-A target with `no_std`. This is the check that keeps the
# hardware-independent core actually hardware-independent: if a crate in
# `crates/` accidentally reaches for `std`, or picks up a host-only
# dependency, this fails.
#
# The host-only tools (the Tauri companion, the CLI) are deliberately NOT
# in this list — they are `std` programs and must never be linked into the
# firmware.
#
# Usage: scripts/check-firmware-portability.sh

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TARGET="${TARGET:-armv7a-none-eabihf}"

# Crates that must compile for the bare-metal target.
FIRMWARE_CRATES=(
    texet-common
    texet-eink-core
    texet-eink-compositor
    texet-eink-simulator
    texet-eink-raster
    texet-document-core
    texet-document-formats
    texet-text-layout
    texet-diagnostics
    texet-media-core
    texet-network-core
    streaming-protocol
    texet-platform-rk29
    texet-firmware-drivers
    texet-ui-model
    texet-ui-render
    texet-reader-state
    texet-ram-fs
    texet-fat32
    texet-reader-app
    texet-remote-render
)

echo "==> Building ${#FIRMWARE_CRATES[@]} firmware crates for ${TARGET} (no_std)"
cd "$ROOT"

ARGS=()
for c in "${FIRMWARE_CRATES[@]}"; do
    ARGS+=(-p "$c")
done

if cargo build --target "$TARGET" "${ARGS[@]}"; then
    echo "==> PASS: every firmware crate builds for ${TARGET} without std."
else
    echo "==> FAIL: a firmware crate does not build for ${TARGET}." >&2
    exit 1
fi

# The kernel must build too, and it is its own workspace.
echo "==> Building the kernel for ${TARGET}"
if ( cd "$ROOT/firmware/kernel" && cargo build --release --target "$TARGET" ); then
    echo "==> PASS: the kernel builds for ${TARGET}."
else
    echo "==> FAIL: the kernel does not build for ${TARGET}." >&2
    exit 1
fi

# The `rk2918` board package is compile-only by design (ADR 0009): the
# RK2918 peripheral base addresses are UNKNOWN. It must still *compile*,
# otherwise it rots unnoticed until someone needs it.
echo "==> Building the kernel with the provisional 'rk2918' feature (compile-only)"
if ( cd "$ROOT/firmware/kernel" && cargo build --release --target "$TARGET" --features rk2918 ); then
    echo "==> PASS: the provisional rk2918 board package still compiles."
else
    echo "==> FAIL: the rk2918 board package does not compile." >&2
    exit 1
fi

echo "==> PASS: the firmware path is portable to bare-metal ARMv7-A."
