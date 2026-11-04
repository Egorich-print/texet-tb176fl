# eink-bench — the E-Ink benchmark suite

Mission §10.5 asks for a reproducible benchmark over ten E-Ink scenarios, with
six quantities measured **separately**. This is that benchmark.

```text
cargo run --release -p eink-bench                  # the table
cargo run --release -p eink-bench -- --repeat 5    # the median of five runs
cargo run --release -p eink-bench -- --json        # machine-readable
cargo run --release -p eink-bench -- --check       # the gate: asserts the suite still measures work
```

**Run it in release.** A debug build measures the unoptimised code, which is
roughly fifty times slower and tells you nothing about the work.

## What it measures

| column | what it is |
|---|---|
| `render ms` | the CPU time to produce the frame — the rasteriser's work |
| `plan ms` | the CPU time the scheduler took to decide what to refresh |
| `convert ms` | the CPU time to convert the frame's pixels into the EBC's source-word format (four 4-bit greys per 16-bit word) |
| `generate ms` | the CPU time to generate the drive codes from the source window and the phase table |
| `transfer ms` | the CPU time to hand the code buffer over, and how many bytes it is |
| `physical ms` | the **modelled** physical refresh time — the scheduler's placeholder policy, **not** a measurement |
| `total ms` | the CPU time of the whole host-side path |
| `e2e ms` | the CPU time plus the modelled physical time |

The suite also prints, for each scenario, the **work** it asks of the panel:
the changed pixels, the driven pixels, the source words and the drive-code
bytes.

## What it does not measure — and why that matters

These are **host** timings, taken on an Apple M5. The target is an ARM
Cortex-A8 in a reader. The numbers here are *not* what the device will take,
and no arithmetic turns them into that. What they are good for is showing
**how much work there is**: if a change makes the work three times bigger,
the table says so, on any machine, in any run.

The one honest projection available today is the workload against the
physical time the scheduler models: the CPU work has to fit inside the
refresh the user is waiting for. On the measured machine the whole
host-side path takes **8–16 ms** while the modelled physical refresh is
**90 ms** (a fast partial), **180 ms** (fast mono) or **1200 ms** (full) —
so the CPU work is not the bottleneck, and no optimisation of it would make
the device feel faster. That is the kind of question the suite is for.

The device's own numbers remain `NOT RUN — HARDWARE REQUIRED`.

## The scenarios

| scenario | what it changes |
|---|---|
| `one-line-update` | one line of a page of text changes |
| `cursor-move` | the text cursor moves by one character |
| `text-scroll` | the view scrolls up by one line |
| `menu-open` | the interface's panel system opens over the reader |
| `page-turn` | the next page of the document is shown |
| `image-display` | a greyscale picture is drawn over the page |
| `video-sequence` | a sequence of frames, each a moving object |
| `full-refresh` | every pixel of the screen changes |
| `partial-update` | a small region changes — the status line |
| `grayscale-to-monochrome` | the same content is thresholded to monochrome |

Every scenario is deterministic — no randomness, no clock, no environment —
and every one of them **changes something**: a scenario that changed nothing
would measure no work, and the `--check` mode fails the run if one does.

The content is the product's own: the document is laid out by the real
renderer and drawn by the real rasteriser, and the interface comes from the
real model (`texet-ui-model`). The panel path is the real driver —
`Rk29Panel::transform`'s own two steps, measured apart: the packing into the
source window, and the phase table's application. The only thing standing in
for hardware is the EBC, exactly as under QEMU.

## A measured run

Apple M5, macOS 27.2, rustc 1.99.1, `--release --repeat 5`:

```text
scenario                  render ms   plan ms convert ms generate ms transfer ms   total ms physical ms     e2e ms
one-line-update              0.230    1.981     0.714     6.975     0.098     9.999        90    99.999
cursor-move                  0.207    1.964     0.702     7.631     0.042    10.546        90   100.546
text-scroll                  3.476    2.501     0.677     6.368     0.073    13.096        90   103.096
menu-open                    3.721    2.300     0.673     9.284     0.117    16.095        90   106.095
page-turn                    0.413    2.771     0.713    10.790     0.053    14.740      1200  1214.740
image-display                1.727    1.704     0.624     7.675     0.058    11.788      1200  1211.788
video-sequence               0.069    1.719     0.605     8.075     0.049    10.517       180   190.517
full-refresh                 0.009    2.001     0.449     7.697     0.041    10.197      1200  1210.197
partial-update               0.484    1.735     0.653     7.350     0.061    10.283        90   100.283
grayscale-to-monochrome      4.932    1.993     0.444     7.556     0.059    14.983      1200  1214.983
```

### What it says

**The drive-code generation dominates, and it does not care how little
changed.** `generate ms` is 6–11 ms in every scenario — including
`cursor-move`, where **52 pixels** differ. The driver applies the phase
table to the **whole panel**: 120 000 source words × 10 phases = 1 200 000
drive codes, every time, for every refresh. A cursor move and a full-screen
redraw cost the same to generate.

That is a finding about the *design*, not about the implementation: the
factory's EBC reads the whole image buffer per phase, so a partial refresh
still needs the whole buffer filled. Whether the driver could fill only the
region it drives is a question about the controller, and the controller is
`BLOCKED_HARDWARE` until the book is powered on. **Until then, the code
follows the factory.**

**The scheduler's own work is small but not free**: 1.7–2.8 ms to diff
480 000 pixels and decide the region. On a device an order of magnitude
slower than this machine, that is a figure worth watching.

**The modelled physical time dominates everything**: 90 ms for a partial,
1 200 ms for a full refresh. The CPU path is 1–2 % of that. The panel is
the slow part, and it always will be — which is why the design is built
around disturbing as little of it as possible.
