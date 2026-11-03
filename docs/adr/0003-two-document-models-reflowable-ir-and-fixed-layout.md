# ADR-0003: Two document models — reflowable DocumentIR + FixedDocument

## Status

Accepted.

## Context

The reader must handle at least reflowable text (TXT, Markdown, JSON, and
eventually EPUB) and eventually fixed-layout content (PDF). A single
universal IR either loses page-final layout (making PDF painfully slow to
re-open) or over-generalises reflowable content (making pagination stateful
and lossy). The codebase already defines `Document` (reflowable DocumentIR)
and `FixedDocument` in `crates/document-core/src/lib.rs`, with a
`DocumentModel` enum distinguishing `Reflowable` and `Fixed`, plus a
`Renderer` trait producing `RenderedPage`.

## Decision

Keep two distinct models. `DocumentIR` (reflowable) is the parser output and
the input to `text-layout`. `FixedDocument` is the paginated output of
layout, consumed by rendering and painting. They share only `common`
geometry and a `title()` accessor. Parsing never produces fixed pages;
rendering never reparses source text.

## Consequences

Positive:
- Reflowable formats enjoy a simple block IR and a testable layout pipeline.
- Fixed formats route around the reflow IR instead of fighting it.
- Pagination state is explicit, not re-derived.

Negative / cost:
- Two data structures, two code paths to maintain.
- Fixed-format renderers (PDF) do not exist yet; only the placeholder enum
  does.
- Documents in memory may need both forms transiently.

## Alternatives considered

1. One universal IR covering both reflow and fixed. Rejected: it either
   bakes in page geometry for reflowable content (wasting memory and
   forcing early pagination) or strips page coordinates from fixed content
   (re-deriving them on every open). Either way it centralises state that
   wants to be computed.
2. Reflow everything, including PDF. Rejected: PDF text streams carry their
   own font mapping and positioning; flattening them into our paragraph IR
   is lossy and expensive on a 192–256 MiB board.
3. Keep only FixedDocument. Rejected: TXT/Markdown reflow benefits from
   being reflowed against the panel size at runtime; freezing it at parse
   time would break rotation and font-size changes.
4. EPUB as a third model. Rejected for now: EPUB is a reflowable HTML/XML
   bundle and maps into `DocumentIR`; no separate model is needed (EPUB
   parsing itself is stubbed, `ParseError::Unsupported`).
