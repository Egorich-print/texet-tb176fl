# ADR-0021: The screen map grows to 13; Browser becomes Remote; Search and Notes are screens

## Status

Accepted and implemented (2026-12-02, product plan). The model, the
companion mock and the 13-screen harness manifest were updated the same day.

## Context

`crates/ui-model` models twelve screens in the mission's order, including
`Browser` and no `Search` or `Notes`. The browser feasibility study rejects a
local Gecko-class browser (memory, ARMv7) and recommends remote rendering
first. Search and notes are core reading features, not sub-dialogs of the
reader, and the plan gives them their own screens.

The companion's fallback mock is generated from the model
(`apps/ui-layout-dump`), and `scripts/check-companion-mocks.py` pins it, so a
screen-map change is a coordinated change, not a local edit.

## Decision

1. The target screen set is: Home, Library, Reader, Search, Notes, Settings,
   Files, System, Network, Remote, Diagnostics, Firmware, Developer (13).
2. `Screen::Browser` is removed. `Remote` is the host-render/browser path.
3. `Screen::Search` and `Screen::Notes` are added, with their own layouts,
   touch targets and partial-update zones.
4. `Screen::ALL`, `layout()`, the navigation tests, `apps/ui-layout-dump` and
   the companion mock are updated in one change; the mock is regenerated, not
   hand-edited.
5. The change is staged after the harness exists, so the old and new maps are
   both visible in the golden corpus.

## Consequences

Positive: the information architecture matches the product; search and notes
are reachable in one tap; the companion shows the device's real map.

Cost: an API break for exhaustive matches; the mock and its gate must be
regenerated; every screen's soundness and hit test must be re-run; the
`Browser` name disappears from the UI, which is a product statement, not a
rename.

## Links

* `crates/ui-model/src/lib.rs`
* `apps/ui-layout-dump`, `scripts/check-companion-mocks.py`
* `docs/PRODUCT-ROADMAP.md` Appendix A
