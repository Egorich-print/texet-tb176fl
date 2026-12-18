# UI & Home · 13 Dec 2026

- Baseline: `68589b0`. See `task.md` and `plan.md`. Host-only work; no device operations. The Board92 and EEPROM stop applied to this phase.
- Scope: 13 screens, reader menu and edge states. Host input does not establish working touch; firmware reported `skipped:no-touch-driver`.
- Review: compare designs, transitions and raster references before updating goldens. Check DDR and held power separately.

- 15 Dec: fixed regressions left by the uncommitted Home work. Stale Home grid/header/progress and localized settings tests updated; note drafts now respect MAX_LABEL bytes and keep the editor open on a refused save; page quotes fit MAX_QUOTE bytes for Cyrillic; hand-edited bookmark labels keep spaces; restore_state no longer starts dirty; feature-matrix marker and ui-layout mock updated; DeviceState is touchable again; docs/INDEX regenerated.
- 15 Dec review: inspected all 13 screens, reader-menu and 17 edge/extra scenes; deliberately updated tests/golden/ui/screens.fnv and re-blessed 14 raster goldens after checking punctuation rendering. Host tests pass: ui-model 28, reader-app 115, ui-kit 23, eink-raster 71, reader-state 31, ui-harness 6. ARM check for changed crates, ddr_model self-test, feature-matrix, index-docs, project-inventory, prepared-images, companion images mock and mission rules pass. Full gate not run; free space is below the 80 GB floor. Hardware remains STOP.
