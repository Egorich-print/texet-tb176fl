# ADR-0008: Goose isolated as an experiment; Rust remains the kernel language

## Status

Accepted.

## Context

A real build attempt of Goose (the experimental language/compiler) was run
on this host: it builds on macOS ARM64 (Apache-2.0), generates a runtime in C,
and fails to cross-compile to `armv7-none-eabi` because the runtime requires
hosted OS services (pthread, mmap, signals, files, cpuid) that are not
available freestanding. The conclusion is recorded in
`research/goose/GOOSE-FEASIBILITY.md` and `research/goose/GOOSE-COMMAND-LOG.md`.

## Decision

Rust remains the kernel language. Goose is treated as an isolated
experiment with a written feasibility verdict; it is **not** integrated into
`firmware/kernel`, into any domain crate, or into the build path. Goose may
still be used host-side for tooling or parser work that runs on the developer
machine, never for code that ships on the device.

## Consequences

Positive:
- No hosted-runtime dependency leaks into the bare-metal kernel.
- The size of the kernel stays bounded (80 024 bytes today).
- The verdict is documented with the actual compiler error, not a guess.

Negative / cost:
- Goose's parser benefits (if any) cannot be reused on-device.
- The experiment consumed time; it is now closed rather than lingering.

## Alternatives considered

1. Integrate Goose into the kernel. Rejected: the cross-compile failed for
   fundamental runtime reasons, and importing a hosted runtime into a bare-
   metal image would require rewriting its entire runtime layer.
2. Replace Rust with Goose once it becomes freestanding. Rejected as the
   default: Rust already builds and passes the QEMU smoke test, and no
   freestanding Goose runtime exists today. Revisit only if a freestanding
   runtime is actually produced.
3. Host Goose runtime plus a Rust shim. Rejected: that still leaves a
   hosted OS dependency in the boot path, which contradicts ADR-0001.
4. Drop Goose entirely without recording the attempt. Rejected: the
   feasibility document exists precisely so the question does not get
   reopened later; keeping a single written verdict is cheaper than
   re-running the experiment.
