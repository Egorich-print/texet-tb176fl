# ADR-0006: Tauri v2 + Svelte 5 as a desktop companion only

## Status

Accepted.

## Context

`apps/desktop-companion` is a Tauri v2 + Svelte 5 (runes) + TypeScript
application under the same workspace. It can call domain crates, but it
pulls in WebKit/Tauri runtime dependencies and an JS build chain. The
firmware product has none of that: `firmware/kernel` is `no_std` Rust on
bare metal. The `MODULE-BOUNDARIES.md` document forbids firmware depending
on host crates; however a companion tool is useful for iterating document
and media behaviour before hardware exists.

## Decision

Tauri + Svelte is an engineering console, run on a developer machine. It is
permitted to depend on the domain crates through an IPC boundary. Firmware
code (`firmware/kernel` and any future driver crate) may never import or
link it. The companion is excluded from the default workspace build and is
only built on machines with Tauri's system dependencies.

## Consequences

Positive:
- Engineers can iterate document/layout/media without flashing a device.
- Domain logic gets a second (host) surface for inspection.
- Firmware remains small and OS-free.

Negative / cost:
- Two UI surfaces to keep consistent; only the companion has rich tooling.
- The companion's startability depends on WebKit availability on the host
  (recorded in `apps/desktop-companion/README.md`).
- Risk of accidental coupling if someone reuses companion components in
  firmware; mitigated by dependency review and ADR-0001.

## Alternatives considered

1. Tauri as the product firmware UI. Rejected: it needs a GPU/WebKit
   runtime and an OS, neither of which exists on the RK2918 bare-metal path.
   The product UI is a direct framebuffer compositor.
2. Native GUI toolkit on the device. Rejected: nothing like it exists for
   this hardware, and it would depend on services we do not have (drivers,
   VFS). Deferred until after bring-up.
3. No companion at all, iterate only in `simulator-cli`. Rejected: CLI
   inspection is necessary but insufficient for debugging complex document
   state and metrics; the companion adds diagnostics without touching
   firmware.
4. Share widgets between companion and firmware. Rejected: Svelte components
   cannot compile to bare metal; sharing only the domain crates (allowed)
   keeps the boundary clean.
