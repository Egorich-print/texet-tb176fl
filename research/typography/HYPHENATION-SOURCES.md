# Russian hyphenation: where the rules could come from

**Status: 2026-12-02 — a decision record in waiting.** Nothing from a third
party is in the tree. This note exists so the decision can be made on facts
rather than on a memory of what other readers do.

## What is needed

Knuth–Liang patterns for `ru`, with the hyphen minima the pattern file itself
declares (left 2, right 2), plus a small matcher. The reader's column holds
roughly forty to fifty Cyrillic characters at the body size, so without
hyphenation a long word pushes a whole line short and the right edge tears.

## The source that exists

`hyph-ru.tex` in **hyph-utf8**, the LaTeX project's consolidated
hyphenation data. Its own header, fetched on 2026-12-02:

* title — "Hyphenation patterns for Russian";
* copyright — **Alexander I. Lebedev, 1999–2003**;
* licence — **LPPL 1.2 or later** (https://latex-project.org/lppl/);
* hyphenmins — left 2, right 2; version 2003/03/10; T2A and UTF-8 encodings;
* file — https://raw.githubusercontent.com/hyphenation/tex-hyphen/master/hyph-utf8/tex/generic/hyph-utf8/patterns/tex/hyph-ru.tex
* the same data as a distribution package, labelled `LPPL-1.3a` —
  https://packages.fedoraproject.org/pkgs/hyphen-ru/hyphen-ru/

## The source that is not usable

LibreOffice ships Russian hyphenation patterns whose licence **its own
licence page lists as "unknown"** (https://api.libreoffice.org/share/readme/LICENSE.html).
This project refuses an artefact whose licence cannot be named, so that route
is closed regardless of quality.

A search for a permissive (MIT, Apache, CC0) set of Russian patterns on
2026-12-02 found none that could be verified; the sets in circulation derive
from Lebedev's work.

## The question, and the three ways

The project's crates are `Apache-2.0 OR MIT`; the kernel is
`GPL-3.0-or-later` (`docs/LICENSE-DECISION.md`). LPPL 1.2+ is a **free** licence
but not a **permissive** one, and whether it may be embedded in a GPL kernel
and a permissive crate is a licensing decision for the owner, not an
engineering one.

1. **Take the LPPL data**, attributed in `docs/THIRD-PARTY-LICENSES.md`, compiled
   into a generated table (the project stays dependency-free: the *data* is
   third-party, not the code). Needs the owner to accept LPPL.
2. **Write our own rules** — a small prefix/suffix rule set. No third-party
   data at all; the quality will be visibly worse, because Russian hyphenation
   is full of exceptions that no short rule set covers.
3. **Defer.** Justification waits with hyphenation: a justified Russian column
   without it produces rivers, which is worse than a ragged edge.

Until one is chosen, no pattern data enters the tree. What typography can do
without it is done: anti-aliased text at every scale the reader uses, and a
paragraph that does not end on a line of one word (C-34).
