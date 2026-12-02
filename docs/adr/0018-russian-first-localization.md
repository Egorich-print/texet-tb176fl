# ADR-0018: The UI is Russian-first, English second

## Status

Proposed (2026-12-02). It waits for the owner's D-15; the plan recommends it.

## Context

The device's audience is Russian-speaking: FB2 and CP1251 are supported, the
factory reader is Russian, and the owner reads Russian and English books. The
current UI labels are hard-coded English words (`HOME`, `LIBRARY`,
`SETTINGS`), and there is no string table, no pluralisation and no locale
for dates or quotation marks.

## Decision

1. A resource table (new `crates/i18n`) holds every user-visible string in
   Russian and English. Russian is the default; English is selectable and
   complete.
2. No screen hard-codes a user-visible string. Keys are stable identifiers;
   the table is checked by a gate for parity and for missing keys.
3. Dates, numbers, quotation marks and hyphenation follow the selected
   locale; Russian uses «…» and the Russian hyphenation patterns.
4. The keyboard layout follows the locale; a search or note field can switch
   layouts without changing the UI language.
5. Diagnostic and developer strings may stay English, but they still live in
   the table (a separate namespace), so they can be translated later.

## Consequences

Positive: the device reads as a Russian product, not a translated prototype;
the same table serves the companion and the simulator; the gate catches a
forgotten string.

Cost: every screen must be touched once; longer Russian strings can break
layouts that were designed with English words; translation maintenance is a
per-release task; pluralisation needs a small rule set.

## Links

* `docs/PRODUCT-ROADMAP.md` Phase 6
* the string checker this decision expects is **not written yet**; when it is,
  it will live at scripts/check-strings.py (plain text, because a link to a
  file that does not exist is worse than no link — the gate says so)
