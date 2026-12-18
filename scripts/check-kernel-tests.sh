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

# The same tests **with a measured VCOM voltage** in the build.
#
# The voltage is a **build-time** input: the kernel reads it from the
# environment while it is compiled (`option_env!` in
# `firmware/kernel/src/vcom_hw.rs`), so the console line that reports the
# voltage says `MEASURED …` in that build and `UNCONFIRMED` in the one
# above. The tests hold in both, and the second run is what checks the
# "measured" wording — the probe image itself carries the unconfirmed
# default.
#
# The number is inside the **panel's** range (E Ink's ED060 datasheet: VCOM
# −2.5 … −0.3 V, i.e. 300 – 2500 mV in magnitude) and is **not** the
# project's own default, so the run checks a build that carries a voltage of
# its own.
echo "==> kernel unit tests (host: with a measured VCOM voltage)"
TEXET_VCOM_MV=1700 TEXET_VCOM_MEASURED=gate-check \
    cargo test --lib --target "$HOST"

# The **ui-frame** suite is a different code path: the experiment returns
# after Home, so the calibration-chain tests are compiled out and the
# reset/Home and run-reuse tests are compiled in. The default run above never
# compiles it, and the plan's host gate (`docs/night-run-plan.md`) asks for
# it explicitly — a green default suite says nothing about the frame the board
# actually drives.
echo "==> kernel unit tests (host: ui-frame)"
cargo test --lib --target "$HOST" --features ui-frame

echo "==> kernel tests (host: held VCOM, including recording bus)"
cargo test --lib --target "$HOST" --features vcom-held
cargo test --lib --target "$HOST" --features panel-pair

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
# …and the library **with its test modules**, which `--lib` alone does not
# compile. The test files are modules of the library (`#[path = "../tests/…"]`),
# so every one of them was outside clippy's view: on 2026-12-07 that hid an
# assertion that could not fail (`0x0000_0000 & !(1 << bit)` —
# `clippy::erasing_op`, deny by default) and eight more lints in the same
# suite. The test that cannot fail is worse than a missing test, because the
# count still looks right.
cargo clippy --lib --tests --target "$HOST" -- -D warnings
# The same with the ui-frame feature: its tests and the run-reuse code are
# not in the default clippy run, and a warning there would otherwise reach
# the board build unnoticed.
cargo clippy --lib --tests --features ui-frame --target "$HOST" -- -D warnings
# The sweep that must not run is still compiled and linted with its feature
# on, so the prepared code cannot rot into something that no longer builds.
cargo clippy --lib --features vcom-sweep --target "$HOST" -- -D warnings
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
# The **flashed** configuration: the board console, the ATAG read, the EBC
# window **and the real panel path**. This is the build that goes into the
# flash, so it is linted like one — the panel path was never linted before,
# and a warning in it only showed up when the image was built.
# The **panel** configuration drives the glass — and a panel-driving image
# may only be built with a **measured** voltage: the kernel refuses the
# build otherwise (`firmware/kernel/src/vcom_hw.rs`), because an unconfirmed
# bias on the glass is what this project's own P1 forbids. It also refuses a
# voltage the **panel** could not take (E Ink's ED060 datasheet: VCOM
# −2.5 … −0.3 V, i.e. 300 … 2500 mV) — so the stand-in here is inside that
# range, and the lint is not an image, so it is linted with a stand-in
# measurement.
TEXET_VCOM_MV=1500 TEXET_VCOM_MEASURED=gate-stand-in \
    cargo clippy --bin tb176fl-kernel --target armv7a-none-eabihf \
    --features rk2918,ebc-window,atag-block,panel-hw -- -D warnings
# The **probe** configuration: the same, plus the VCOM probe that replaces the
# panel drive. This is the next image on the board, and it is linted too.
cargo clippy --bin tb176fl-kernel --target armv7a-none-eabihf \
    --features rk2918,ebc-window,atag-block,panel-hw,vcom-probe -- -D warnings
# The scan configuration adds board-only code and the early-boot markers.
# Lint the complete combination that is built for the device, not just its
# probe subset.
cargo clippy --bin tb176fl-kernel --target armv7a-none-eabihf \
    --features rk2918,ebc-window,atag-block,panel-hw,vcom-probe,i2c-scan -- -D warnings

# The **board-only** features name addresses that exist only on the
# teXet TB-176FL. Built for the host they cannot work: the first access
# faults, and a fault inside a test run is a segfault that says nothing about
# the code under test. The library therefore refuses them at compile time
# (`firmware/kernel/src/lib.rs`), and that refusal is checked here — a host
# build of each of them must fail **with that message**, not with some
# unrelated error.
echo "==> board-only features are refused on the host"
BOARD_ONLY_FAILED=0
for feature in rk2918 panel-hw vcom-probe ebc-window atag-block i2c-scan; do
    output="$(cargo build --lib --target "$HOST" --features "$feature" 2>&1 || true)"
    if printf '%s' "$output" | grep -q "cannot be built for the host"; then
        echo "    PASS: the $feature feature does not build for the host"
    else
        echo "    FAIL: the $feature feature built for the host" >&2
        printf '%s\n' "$output" | tail -20 >&2
        BOARD_ONLY_FAILED=1
    fi
done
if [ "$BOARD_ONLY_FAILED" -ne 0 ]; then
    exit 1
fi

# A **panel-driving** image may only be built with a voltage that can be
# **traced** — a meter reading, or a source that says where the number came
# from.
#
# The probe (`vcom-probe`) replaces the panel drive, so it may carry the
# project's own unconfirmed default — measuring the voltage is its whole
# job. The panel drive puts the bias on the glass, so the kernel refuses
# that configuration outright when the build carries neither a measurement
# nor a source (`firmware/kernel/src/vcom_hw.rs`). The refusal is checked
# here: the build must fail **with that message**, and it must fail when the
# environment is clean — every one of the three variables cleared, because a
# source left over in the environment would (rightly) let the build through.
echo "==> a panel-driving image needs a traceable VCOM voltage"
PANEL_OUTPUT="$(env -u TEXET_VCOM_MV -u TEXET_VCOM_MEASURED -u TEXET_VCOM_SOURCE \
    cargo build --lib --target armv7a-none-eabihf \
    --features rk2918,ebc-window,atag-block,panel-hw 2>&1 || true)"
if printf '%s' "$PANEL_OUTPUT" | grep -q "needs a VCOM voltage that can be traced"; then
    echo "    PASS: the panel configuration is refused without a traceable voltage"
else
    echo "    FAIL: the panel configuration built without a traceable voltage" >&2
    printf '%s\n' "$PANEL_OUTPUT" | tail -20 >&2
    exit 1
fi

# And the other half of the rule: a **source** must let the build through —
# a rule that refuses everything is satisfied by refusing everything.
#
# The number here is the factory's own held VCOM code on this board
# (1730 mV, read 2026-11-30 through the factory's working I2C stack —
# `research/eink/VCOM-FACTORY-HELD-CODE.md`), and it is inside the glass's
# own band.
PANEL_SOURCE_OUTPUT="$(env -u TEXET_VCOM_MEASURED \
    TEXET_VCOM_MV=1730 TEXET_VCOM_SOURCE="2026-11-30 the factory's own held VCOM register" \
    cargo build --lib --target armv7a-none-eabihf \
    --features rk2918,ebc-window,atag-block,panel-hw 2>&1 || true)"
if printf '%s' "$PANEL_SOURCE_OUTPUT" | grep -q "Finished"; then
    echo "    PASS: the panel configuration builds with a source"
else
    echo "    FAIL: the panel configuration was refused with a source" >&2
    printf '%s\n' "$PANEL_SOURCE_OUTPUT" | tail -20 >&2
    exit 1
fi
