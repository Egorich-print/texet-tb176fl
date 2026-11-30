# ADR-0001: Bare-metal Rust 2024 as the primary runtime

## Status

Accepted (2026-10-30).

## Context

The teXet TB-176FL ships factory firmware that is Linux 2.6.32.27 + Android on
a Rockchip RK2918 (`E-006`, `E-007`, `E-002`). The mission goal is a
self-contained reader that owns the panel, touch and storage directly,
without a general-purpose OS in the boot path. The repository already pins
Rust 2024 in `rust-toolchain.toml` (now rustc 1.100.0) and ships a bare-metal
kernel skeleton under `firmware/kernel` that builds to a 80 024-byte ARM ELF
and passes the QEMU smoke test (`scripts/run-qemu-smoke.sh`).

Alternatives considered have very different cost shapes: running as an Android
user app reuses the factory stack but cedes ownership of the panel/flash
policy to it and still carries the Linux boot chain; Buildroot-first makes
Linux the product and turns bare metal into an experiment; Rust+Android keeps
two runtimes alive at once. The device has ≥192 MiB of RAM and a NAND flash
budget, so a tiny, allocation-free kernel is realistic.

## Decision

Rust 2024 (`no_std`, `panic = "abort"`, edition 2024) is the primary
runtime and the product is bare metal. `firmware/kernel` is the entry
point of the firmware; domain crates under `crates/` stay `no_std`
capable. No Linux, Buildroot image or Android runtime is part of the
boot path of the product. Buildroot is confined to diagnostic work (see
ADR-0010).

## Consequences

Positive:
- Tiny footprint and predictable latency on a 192–256 MiB ARM board.
- The whole kernel boot path can be tested on the host's toolchain with
  `cargo build --release --target armv7a-none-eabihf` and under QEMU.
- `diagnostics` and other early-boot code stay allocation-free by
  construction.

Negative / cost:
- No OS services: scheduling, files, network, USB must be either
  implemented or consciously deferred (recorded in
  `docs/KNOWN-LIMITATIONS.md`).
- Bring-up cost falls entirely on this project.
- Debugging on real hardware requires UART and a flashing path, both
  `HARDWARE REQUIRED`.

## Alternatives considered

1. Linux on the device (factory or custom kernel). Rejected as the product
   runtime: it keeps the heavy Android/Linux boot chain, the factory E-Ink
   ioctls (`requestEpdMode`) would still need to be mirrored, and it does
   not let us own the panel refresh policy. It is retained only as a source
   of proven panel behaviour to copy into our firmware once a device exists.
2. Buildroot-first. Rejected as the product: see ADR-0010. It would make
   bare metal the experiment rather than the product and would push the
   real product features (fast partial refresh, ghosting control) behind
   a Linux driver model we do not need.
3. Rust + Android (code in Rust, packaged as an Android app). Rejected:
   it still needs the factory userspace, the Android framework and its
   E-Ink service, doubling the runtime and preventing the no-alloc boot
   path this project exists to build.
4. C/C++ bare metal. Rejected in favour of Rust: memory safety and the
   2024 edition feature set are important on a device we cannot easily
   debug, and the toolchain is already pinned.
