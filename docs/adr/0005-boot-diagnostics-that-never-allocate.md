# ADR-0005: Boot diagnostics that never allocate

## Status

Accepted.

## Context

The milestone protocol (`crates/diagnostics`) runs before the kernel can
possibly have a heap: `.bss` is only just zeroed and no allocator exists.
`CollectingSink` stores at most `MAX_RECORDS = 16` records, each a
`Milestone` (Copy enum) plus an optional `&'static str`. The kernel emits
12 milestones from `BOOT_ENTER` to `UI_READY` and the `TB176FL_BOOT_OK`
sentinel, and the QEMU smoke script asserts their presence and order.

A panicking or failing allocator before boot would mask the actual failure,
so diagnostics must not depend on allocation at all.

## Decision

`Milestone`, `MilestoneRecord`, `CollectingSink` and `BootLog` are
allocation-free by construction. Sinks are either fixed-size (collecting)
or anything implementing `MilestoneSink` — including a no-op. All detail
strings are `&'static str`; no `String` and no `alloc::vec::Vec` appears
in `crates/diagnostics`. The crate's dependency list contains only
`common` and `core`.

## Consequences

Positive:
- Diagnostics work in the first microseconds of boot, before memory setup.
- The QEMU smoke test can assert ordering and count without flakiness.
- No allocator bug can silence a boot failure.

Negative / cost:
- at most 16 records; a longer trace drops later entries (`dropped()`).
- Detail strings cannot be formatted at runtime; they must be literals.
- Any richer diagnostic output (hex, addresses) uses `core::fmt::Write`
  directly against the UART, outside the milestone protocol.

## Alternatives considered

1. Allocate with a simple bump allocator during early boot. Rejected: that
   allocator itself needs verifying, and a fault inside it would produce no
   trace at all. It also conflicts with the `MemoryReady` milestone that
   explicitly records "no-heap".
2. Use a variable-length ring backed by a fixed buffer and formatted text.
   Rejected: formatting into a buffer still requires indexing logic and
   offers no benefit over the structured enum at this stage.
3. Stream diagnostics directly to UART, no sink. Rejected: then the smoke
   test could not assert completion or order from captured output
   deterministically; the collecting sink keeps that check stable.
4. Defer diagnostics until after memory setup. Rejected: the whole point of
   the protocol is to localise the earliest failures, which occur before
   memory is ready.
