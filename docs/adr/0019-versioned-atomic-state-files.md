# ADR-0019: State files are versioned, line-oriented and written atomically

*Update 2026-12-02:* the container this decision describes exists on the host —
`crates/reader-app/src/persist.rs` writes the reader's state to `STATE.0` and
`STATE.1` alternately, with a generation and an FNV-1a checksum per slot, and
takes the newest slot that verifies. It has done so on a card image in RAM;
the board does not save yet (it has no input loop), and no real card has been
written.

## Status

Accepted (2026-12-02, product plan).

**Format note (2026-12-02):** the document line gained an optional page
count — `d <path> <page> <total>`. A line written before it loads with the
total unknown (0), so the format stays backward-readable; the count is what
lets Home and the library show progress without reopening every book.

**Library order (2026-12-02):** an `o <NAME|SIZE|RECENT>` line carries
the library's sort. A state written before it loads with `NAME`; an unknown
value is skipped rather than breaking the file.

**Note anchors (2026-12-02):** a plain bookmark stays `b <path> <page>
<label>`; a note is `q <path> <page> <quote> <label>`, with the quote
escaped and bounded. An unknown `q` line is skipped by an older reader, and
a `b` line still means a bookmark with no quote.

## Context

`crates/reader-state` already stores positions, bookmarks and history in a
small line-oriented text format, tolerant on read and bounded on write. It is
saved only on the host (`host::save_file`), while the device keeps it in RAM.
The product needs settings, a library index, covers, annotations and reading
statistics, all on a card that can be removed and a device that can lose power
at any moment.

## Decision

1. Every state file starts with a version header (`#texet-<format> 1`).
2. Fields are escaped (`\\`, `\s`, `\n`, `\t`); unknown lines are
   skipped, unknown keys are preserved where the format allows it; limits on
   length and count are checked before memory is taken.
3. A whole-file update is written to a temporary file, flushed, then renamed.
   A journal is appended and periodically compacted; an incomplete tail is
   truncated on open.
4. `library.idx` is a **cache**: deleting it must lose no user data; a rebuild
   scans the card. Positions, bookmarks, notes and settings are the source of
   truth and are backed up before a migration.
5. One writer per file. The storage service owns the write; UI asks for it.
6. A power-cut test injects a failure at every step; the file must open in a
   defined state (old, new or truncated-but-valid), never half-parsed.

## Consequences

Positive: no serialisation dependency; files are readable and diffable; a
corrupt cache is recoverable; power loss is a tested case, not a hope.

Cost: text is larger than a binary format; atomic rename depends on the
filesystem; a card removed mid-write still needs a clear error path; the
formats need migrations and a compatibility policy.

## Links

* `crates/reader-state/src/lib.rs`
* `docs/PRODUCT-ROADMAP.md` §3.5, Appendix C
