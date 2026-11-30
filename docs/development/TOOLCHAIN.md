# Toolchain — teXet TB-176FL

Source: `rust-toolchain.toml`, `docs/MISSION-STATE.md` §3.1, build commands verified 2026-10-30.

## Pinned compiler

- `rust-toolchain.toml`: channel `1.100.0`, components `rustfmt`, `clippy`, profile `minimal`.
- Targets: `armv7a-none-eabihf`, `armv7a-none-eabi` (installed via rustup; rustc active shows 1.100.0).
- Verified active: the exact 1.100.0 toolchain selected by the repository pin; run `rustc --version` for the host build's commit hash.
- Host triple: `aarch64-apple-darwin`. Cross triple (firmware): `armv7a-none-eabihf`.
- Edition: 2024 (workspace `edition.workspace = true`).

## Linker & kernel

- Bare-metal target `armv7a-none-eabihf` uses `firmware/kernel/linker/qemu.ld` (workspace root target dir).
- Build: `cd firmware/kernel && cargo build --release --target armv7a-none-eabihf`.
- No host libc link for the kernel (pure `#![no_std]` + `core`).

## Verification target

- QEMU `qemu-system-arm`, machine `realview-pb-a8` (ARM Cortex-A8 — matches SoC core family) (ADR 0007).
- Binary `/opt/homebrew/bin/qemu-system-arm` on this machine (path may differ elsewhere).
- Run `bash scripts/run-qemu-smoke.sh` (scripts in repo root).

## Additional tooling

- `rustup` + components rustfmt/clippy (rust-toolchain requests them).
- Python 3 + `tools/firmware-extract/extract_firmware.py` (stdlib only) for the factory image.
- `unar` 1.10.8 (not p7zip/7-Zip) to extract the vendor RAR5 archive (methods m3:22/m3:17).
- A Rockchip `rkdeveloptool` / Upgrade Tool v1.5 would be needed for actual device flashing
  (not installed in this repo; generic approach documented in research/boot/FLASHING-PROCEDURE.md).
- Optional host `clang` (used in Goose experiment) but no ARM sysroot; rav1d cross compile failed
  without `arm-linux-gnueabihf-gcc`.

## Reproduce from scratch

```
# 1. rustup toolchain (auto from rust-toolchain.toml)
rustup show                          # should report 1.100.0 active

# 2. host build + tests
cargo build
cargo test

# 3. kernel + qemu smoke
cd firmware/kernel && cargo build --release --target armv7a-none-eabihf
cd ../.. && bash scripts/run-qemu-smoke.sh

# 4. simulator CLI
cargo run -p simulator-cli -- tests/fixtures/sample.md --format md --ascii --size normal

# 5. firmware (re-derives artifacts; signature-driven)
python3 tools/firmware-extract/extract_firmware.py \
  research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img /tmp/tb176fl-out
```

Note: GNU RAR extraction prefers `unar` over p7zip/7-Zip per MISSION-STATE (p7zip refuses m3:22).

Cross-ref: `docs/development/BUILD.md`, `docs/development/TESTING.md`.
