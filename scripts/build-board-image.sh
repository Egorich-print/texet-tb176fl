#!/usr/bin/env bash
#
# Build the image the TB-176FL's loader can boot.
#
# # Why this script exists
#
# The kernel's own `firmware/kernel/.cargo/config.toml` links it with
# `linker/qemu.ld` — the **QEMU model's** linker script, whose ORIGIN is
# 0. That is right for the model and wrong for the board, and nothing about
# it fails loudly: a board build without the `board.ld` override produces a
# perfectly well-formed ELF in which **every absolute address is 16 MiB too
# low**. The stack pointer becomes 0x0105d480 instead of 0x614681c0, the
# first store of the return address lands outside DRAM, and the CPU stalls on
# the bus with no exception and no output at all.
#
# That is exactly what the fourth write did: the loader verified the image's
# SHA-1, jumped to 0x60408000, and the board said nothing, forever
# (`E-266`, `research/boot/BOARD-LINK-BASE.md`).
#
# So the board image is built **here**, and only here:
#
#   * the link base is the board's, always;
#   * `scripts/ram-boot-image.py --board` refuses an image whose layout is
#     not the board's — the vector table at the handover address, the stack
#     and the 16 MiB heap inside the board's System RAM, and the literal the
#     CPU actually loads into SP;
#   * `scripts/make-boot-image.py --verify` applies the **loader's own**
#     rules to the container that wraps the kernel.
#
# Usage:
#   scripts/build-board-image.sh              # the release image
#   OUT_DIR=~/somewhere scripts/build-board-image.sh
#
# This script never talks to the device. Writing the image is a separate,
# owner-approved step (`docs/flashing/RECOVERY-PLAN.md`).
#
# # The image's SHA-256 depends on **where the repository sits**
#
# The kernel is its own cargo workspace, and its path dependencies
# (`../crates/…`) live **outside** that workspace's root, so rustc records
# their **absolute** source paths in the panic-location strings — and those
# strings are in the release ELF, and the ELF is in the image. The same
# commit therefore hashes **differently** in two checkouts:
#
#   /Volumes/Netac_SSD/ai-workstation/Projects/texet-tb176fl  →  b632d4a8…837c3
#   /tmp/any-other-path                                      →  32f3e7d4…7710c
#
# Both are correct images; they are simply different bytes. So an approved
# image is bound to the path it was built at: **write the archived file, do
# not rebuild it somewhere else** (`E-271`).

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT/firmware/kernel"

OUT_DIR="${OUT_DIR:-/tmp/ram-boot}"
mkdir -p "$OUT_DIR"

# The features that make the image a **board** image: the real panel
# registers, the board's console, the ATAG block the loader hands over, the
# EBC window the waveform lives in, and the VCOM probe.
FEATURES="rk2918,ebc-window,atag-block,panel-hw,vcom-probe"

# The board's ELF gets its **own target directory**. It must: the QEMU smoke
# test builds the *same* target in release with `linker/qemu.ld`, and the two
# artifacts used to fight over one path — the smoke test's build replaced the
# board's ELF, the gate's linker check then found a QEMU-linked ELF where it
# expected the board's, and it reported a SKIP instead of a failure. That is
# how a board image linked for the QEMU model reached the device with a green
# gate (`E-266`).
BOARD_TARGET_DIR="$ROOT/firmware/kernel/target/board"
mkdir -p "$BOARD_TARGET_DIR"

# The link base. `RUSTFLAGS` **replaces** the `rustflags` in
# `.cargo/config.toml` — it does not add to them — so the board's linker
# script and the map file are both named here.
export RUSTFLAGS="-C link-arg=-Tlinker/board.ld -C link-arg=-Map=$BOARD_TARGET_DIR/tb176fl-kernel.map"
export CARGO_TARGET_DIR="$BOARD_TARGET_DIR"

echo "==> board image: building the kernel (release)"
cargo build --release --target armv7a-none-eabihf --features "$FEATURES"

ELF="$BOARD_TARGET_DIR/armv7a-none-eabihf/release/tb176fl-kernel"
if [ ! -f "$ELF" ]; then
    echo "build-board-image: no ELF at ${ELF}" >&2
    exit 1
fi

echo "==> board image: the flat kernel (with the board's layout check)"
python3 "$ROOT/scripts/ram-boot-image.py" "$ELF" --board \
    --out "$OUT_DIR/tb176fl-kernel.bin"

echo "==> board image: the loader's container"
python3 "$ROOT/scripts/make-boot-image.py" \
    --kernel "$OUT_DIR/tb176fl-kernel.bin" \
    --out "$OUT_DIR/our-boot.bin"

echo "==> board image: the loader's own rules"
python3 "$ROOT/scripts/make-boot-image.py" --verify "$OUT_DIR/our-boot.bin"

SECTORS=$(( ( $(wc -c < "$OUT_DIR/our-boot.bin") + 511 ) / 512 ))
echo
echo "image:   $OUT_DIR/our-boot.bin"
echo "kernel:  $OUT_DIR/tb176fl-kernel.bin"
echo "sectors: ${SECTORS} (512 bytes each, starting at the boot partition)"
echo "sha256:  $(shasum -a 256 "$OUT_DIR/our-boot.bin" | cut -d' ' -f1)"
