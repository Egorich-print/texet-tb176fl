# ADR-0010: Buildroot as an optional research/diagnostic environment

## Status

Accepted.

> **Correction 2026-11-04 (teardown):** the board's SoC is a **Rockchip RK2906**,
> not an RK2918 (`E-002b`), and the E-Ink panel is **not** on SPI — it sits behind
> the EBC's 8-bit parallel bus on GPIO0 (ADR-0012). The Buildroot role is
> unchanged; only the die name and the "E-Ink SPI/I2C capture" phrase below are
> out of date.

## Context

Buildroot can produce a minimal Linux userspace for the RK2918 that is
useful for probing hardware (reading `/proc/iomem`, dumping the EPDC kernel
driver, listening to UART). The product itself is bare metal, and the
factory image is already Linux/Android. Running Linux on the device in the
lab is therefore a measurement aid, not a shipping configuration.

## Decision

Buildroot, if used, is a diagnostic and research tool: it boots only on a
development board / device in the lab and exists to discover addresses,
registers and timings that the bare-metal firmware will later consume. It
is not shipped, not part of the product boot, and does not replace the
bare-metal runtime (ADR-0001). Findings derived from it are downgraded to
`INFERRED` or `CORROBORATED` until confirmed against the physical panel.

## Consequences

Positive:
- The probe work (RAM boot, partition dump, E-Ink SPI/I2C capture) has a
  ready Linux environment to lean on.
- It keeps bare-metal discipline: only verified facts flow into firmware.
- No Buildroot requirement is added to the default workspace build.

Negative / cost:
- Lab-only usage depends on a working flashing path, itself
  `HARDWARE REQUIRED`.
- Linux behaviour could be mistaken for a product requirement if it is not
  labelled; every derived fact is tagged with its confidence level.
- Maintaining a Buildroot tree is extra work unrelated to the product.

## Alternatives considered

1. Buildroot as the product. Rejected: it would make Linux the shipping
   runtime and turn the bare-metal work into a prototype (ADR-0001), while
   still paying the Linux boot cost on a ~192–256 MiB board.
2. No Buildroot at all, probe in pure bare metal. Rejected: Linux saves
   time when resolving unknown registers (Q-002, Q-003) because the factory
   Android drivers are already wired to them. We use it as a tool, then
   throw it away.
3. Factory Android as the probe environment. Rejected as a rebuild but
   acceptable as a fallback: the vendor firmware already exposes the needed
   `/proc` and sysfs, so we do not necessarily need Buildroot; Buildroot is
   kept as a controlled, reproducible option.
4. Merge Buildroot into the cargo workspace. Rejected: it is not Rust, has
   different build inputs, and would clutter a workspace whose default build
   must stay fast (`cargo build` / `cargo test`).
