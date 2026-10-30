# ADR-0002: Hardware-independent E-Ink compositor behind a PanelBackend trait

## Status

Accepted.

## Context

The E-Ink controller type, register map, waveform format and refresh modes
are still `UNKNOWN` (`E-043`, `E-044`). The factory ROM uses
`/dev/graphics/fb0` with a `requestEpdMode` ioctl and a partial-write
path (`E-040`, `E-042`). No real panel driver exists, and no physical
device is available. Despite that, the document, layout and refresh-scheduling
logic must be developed and tested now, or the project stalls until hardware
arrives.

`crates/eink-core` provides the framebuffer, dirty regions and scheduler;
`crates/eink-compositor` exposes `Compositor<B: PanelBackend>` with a
`PanelBackend` trait whose methods are `refresh`, `dims`, `name`
(`crates/eink-compositor/src/lib.rs`). `crates/eink-simulator` implements
this trait against a simulated panel with a `GhostingModel`.

## Decision

The compositor is hardware-independent. All panel access goes through the
`PanelBackend` trait. Application and document code depend only on the
compositor and the trait; they never touch MMIO or a controller. The real
driver, when it eventually exists, will be just another `PanelBackend`
implementation. This makes the real panel, the host simulator and recording
stubs interchangeable.

## Consequences

Positive:
- UI, layout, scheduler and ghosting logic can be developed and tested
  without a device, against the simulator.
- The refresh path is a single code path; no `#[cfg(host)]` forks.
- A future real driver has a narrow, well-defined contract.

Negative / cost:
- Every `PanelBackend` must honour "drive exactly `plan.region`"; the contract
  is enforced by review, not by types.
- Performance assumptions (timing placeholders in the simulator) are not
  backed by measurements; they must be revisited after bring-up.

## Alternatives considered

1. Driver-first: write the teXet controller driver before the compositor.
   Rejected: the controller protocol is `UNKNOWN` (`E-043`) and there is no
   device to probe; a driver cannot be written safely and would have to be
   partly fabricated, violating ADR-0009.
2. Port a Linux fbdev driver. Rejected: the product is bare metal (ADR-0001),
   and fbdev would pull in a large kernel abstraction whose performance and
   memory cost do not fit this device.
3. Skip the seam and link the compositor directly to a guessed MMIO block.
   Rejected: same class of problem as ADR-0009; no verified addresses exist.
4. Build the compositor without any simulator. Rejected: it would leave the
   refresh scheduler unexercised, which is the one subsystem most in need of
   host testing before hardware arrives.
