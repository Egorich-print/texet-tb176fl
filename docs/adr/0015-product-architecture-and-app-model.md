# ADR-0015: One image with an app registry; IPC is a later transport

## Status

Accepted (2026-12-02, product plan).

## Context

The product branch is a single bare-metal image. `crates/reader-app` is the
only application, `crates/ui-model` owns the screen model and the
navigation, and there is no MMU, scheduler or process model in the boot path.
ADR-0013 targets Vivanta as the long-term base, but Vivanta's ARMv7-A support
is a stub, so the reader cannot wait for it.

The plan needs more applications (library, files, settings, notes, search,
diagnostics) and a single writer for each piece of state, without turning the
next release into an operating-system project.

## Decision

1. Through year 2 the product stays **one image**. Services are in-process
   modules with explicit ownership: `storage`, `config`, `library`,
   `state`, `display`, `input`, `power`, `clock`, `log`, `update`.
2. Applications implement an `App` contract (`id`, `title`, `on_enter`,
   `on_input`, `render`, `on_exit`, `save`). A `Shell` owns the screen
   stack, dialogs and focus; the existing `Screen` enum becomes the shell's
   vocabulary, not the whole application.
3. UI never writes files directly. It calls a service. The same call shape is
   the future IPC message.
4. When Vivanta EL0 lands (ADR-0013 Phase 2), the contracts become messages and
   the apps become processes. Screens are not rewritten; the transport changes.
5. No plugins, dynamic loading or third-party app store before the MMU,
   processes and a permission model exist.

## Consequences

Positive: the reader ships while the OS research continues; state ownership is
explicit; the later port to EL0 is a transport change, not a redesign.

Cost: no isolation between apps yet; a bug in one screen can corrupt another's
state if it bypasses the service; the `App` contract is an in-repo API that
will break once before the IPC version settles.

## Links

* `docs/adr/0013-vivanta-as-the-base.md`
* `crates/reader-app/src/lib.rs`, `crates/ui-model/src/navigation.rs`
* `docs/PRODUCT-ROADMAP.md` (plan)
