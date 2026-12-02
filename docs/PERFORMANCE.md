# Performance — budgets and measurements

**Status:** 2026-12-02. No product metric has been measured on the physical
device yet; the panel has not been driven (see `docs/KNOWN-LIMITATIONS.md`
§1). This file is the place where each number, its method and its date will
live. A budget is not a measurement.

## Budgets

| Metric | Budget | Method | Measured? |
|---|---|---|---|
| Cold boot to library | ≤ 1.5 s | UART timestamps + video | no |
| Wake from sleep to page | ≤ 1.0 s | timestamps + video | no |
| Page turn (tap → ready) | ≤ 400 ms, CPU ≤ 100 ms | host harness + device log | no |
| Open EPUB 1 MiB / 300 pages | ≤ 2 s | host harness on the corpus | no |
| Scan 100 books off a card | ≤ 10 s | host harness on a generated card image | **host only** (see below) |
| Search 300 pages | ≤ 300 ms | host harness | no |
| Search a 1000-book index | ≤ 100 ms | index harness | no |
| App + caches | ≤ 24 MiB, peak ≤ 48 MiB | kernel heap statistics | no |
| Standby | ≥ 2 weeks | current measurement or a logged discharge | no |
| Reading | ≥ 20 h | discharge / current | no |

## What exists today

- The host pipeline (parse → paginate → raster → compositor → refresh plan)
  runs in `apps/simulator-cli` and in `apps/ui-harness`. It is the right
  place to time a page, a search and a library scan without a device.
- The QEMU smoke test (`scripts/run-qemu-smoke.sh`) asserts milestones and
  the reader's numbers, not latency.
- The kernel prints the **refresh duration** the driver measured
  (`display::PanelProbe::refresh_ns`), and the device's own boot trace is the
  source for the panel's timing once the rail is up.
- `scripts/product-bench.py` runs `apps/product-bench` and holds four
  scenarios to **host regression ceilings** — deliberately loose, an order of
  magnitude above the measurement, so the gate catches a change in the shape
  of the work rather than a noisy afternoon. It is a floor, not a budget.

## Host measurements (2026-12-02)

The first run of `scripts/product-bench.py` on the development machine
(macOS arm64, release build):

| Scenario | Host average | Regression ceiling |
|---|---:|---:|
| `page-turn` | 3.76 ms | 100 ms |
| `open-pages` | 60.25 ms | 1000 ms |
| `search` | 10.40 ms | 500 ms |
| `library-scan` | 0.01 ms | 100 ms |

The fixture book paginates to **1919 pages** at 600x800 — larger than the
300-page book the device budget names — so the search and open numbers cover
more work, not less. The library scenario lists **500 books**.

These are **host** numbers. They are not the device's, they do not become
the device's, and the ceilings exist only to catch a regression of their own
kind.

### The card scan (2026-12-02)

A boot's own storage work — mount the volume, walk it, copy the books into
the shelf — is timed as `import-scan`. The gate **builds the card** for the
scenario (`scripts/make-card.py --books 100`: 100 books of about 5 KB in ten
directories, every fifth with a Cyrillic long name, 553 984 bytes in all) and
hands it to `apps/product-bench` through `TEXET_CARD_IMAGE`, so the number
is measured against the plan's own acceptance case rather than a store of
names:

| Scenario | Host average | Ceiling | Plan's budget |
|---|---:|---:|---:|
| `import-scan` (100 books, 553 984-byte card) | **≈5 ms** (4.35–5.09 over runs) | 10 000 ms | ≤ 10 s |

Two honest readings of that number. It is a **host** measurement: the card
is an image in RAM and the CPU is not the RK2906, so the device's scan will
be slower — an order of magnitude slower would still be two orders under the
budget. And the books are synthetic (~5 KB each, and each is parsed once more
to learn its title), so a card of real 1 MiB books would cost more per book;
the scenario measures the **storage path's** shape, not a real library's
parse cost.

## Anti-aliased text (2026-12-02)

`tools/gen-font-aa.py` adds a 4-bit coverage atlas for every scale the
reader uses (1, 2, 3, 4, 6, 8) — 1.7 MB of `.rodata`; the bitmap table
remains the metric source. The hot paths did
not move beyond run-to-run noise: a later run of the same check measured
`page-turn` 3.99 ms, `open-pages` 49.52 ms and `search` 9.24 ms.

## Rules

- Every published number carries its date, the command that produced it and
  whether it was measured on the host, in QEMU or on the board.
- A host number is not a device number. A QEMU number is not a device number.
- A skipped or failed measurement is recorded as such; it is never filled in
  with an estimate and left unlabelled.
