# Contributing

Thank you for helping build an evidence-led, portable E-Ink reader stack.
Host-only improvements, document fixtures, UI work, simulator models and new
hardware research are all useful; an attached reader is not required.

## Start here

* To add a device, read `PORTING.md`, copy `docs/ports/PORT-TEMPLATE.md`, then
  open a **New hardware port** issue.
* To contribute a measurement, use the **Hardware evidence** issue template.
* For code, open a focused PR and follow
  `docs/architecture/MODULE-BOUNDARIES.md`.
* For current limitations, read `docs/MISSION-STATE.md` and
  `docs/KNOWN-LIMITATIONS.md`; the TB-176FL panel stack is not release-ready.

Please search existing issues before opening a duplicate. Do not use a public
issue to disclose credentials, private keys, personal dumps or an unreported
security vulnerability; see `SECURITY.md`.

## Evidence rules

Use the repository's confidence vocabulary:

* `VERIFIED` — directly read from the named device or its identified factory
  artefact, with a reproducible method;
* `CORROBORATED` — supported by independent evidence, but not directly measured
  on the target;
* `INFERRED` — a reasoned interpretation that still needs a decisive test;
* `UNKNOWN` — not established.

Cite the evidence ID and artefact/log location for hardware claims. State the
board revision, image SHA-256, command and observed output. Rebuild UART logs
into lines before analysing them; chunked reads can split the number or flag
being sought. A missing string in a raw chunk log is not evidence of absence.

Never turn an RK29/RK2906 fact into a fact about another Rockchip part without
new evidence. Do not copy MMIO addresses, power timings, voltages, waveforms or
partition maps from a similar reader and mark them verified.

## Development setup

The workspace pins Rust 1.100 and uses Rust edition 2024. Install the targets
listed by the existing scripts rather than replacing the pinned toolchain.
The desktop companion uses Tauri v2, Svelte 5 and its own package manager
configuration; it is a development tool, not a firmware dependency.

Useful first checks:

```bash
cargo build
cargo test
bash scripts/check-firmware-portability.sh
bash scripts/run-qemu-smoke.sh
bash scripts/check-mission-rules.sh
```

Before a substantial change is complete, run the full gate:

```bash
bash scripts/gate.sh
```

Some optional hardware/vendor-payload checks skip when their deliberately
uncommitted inputs are absent. Report actual passes and skips; never describe a
skip as a hardware validation. UI changes should include host tests and a
responsive-layout check at desktop and narrow/mobile widths.

## Architecture and code changes

* Keep domain crates `no_std`-capable and dependency-light.
* Keep Tauri, Svelte, filesystem, network and other host facilities out of the
  firmware dependency graph.
* Put MMIO and unsafe hardware access in the appropriate platform/driver leaf,
  not in parsers, layout, UI or refresh policy.
* Preserve bounded parsing, allocation and wire-protocol limits.
* Add regression tests for failure paths as well as the successful path.
* Add every new crate to the root workspace and to
  `docs/architecture/MODULE-BOUNDARIES.md` in the same PR.
* Record architectural trade-offs in an ADR when changing dependency direction
  or introducing a cross-platform abstraction.
* Keep commits small and reviewable. Do not mix generated build output or
  unrelated formatting into a hardware change.

The repository also explores other toolchains where they are useful, but a new
Zig/WASM/GPUI/Svelte component must solve a concrete problem and include its
build/test instructions. Do not rewrite the portable core merely to change
languages or frameworks.

## Hardware and flashing safety

The default workflow is read-only. No build, test or CI command may write a
connected device. Flashing requires separate, explicit authorisation and the
device-specific preflight, backup and verification process described in
`PORTING.md`. Never add destructive flash commands to a general-purpose script.

Synthetic waveforms and guessed power sequences must never reach real glass.
Keep factory boot and recovery available. Do not ask a maintainer to run an
unreviewed image on their device, and do not promise that maintainers will test
or repair contributed hardware.

## Third-party material and secrets

* Do not commit proprietary firmware originals, extracted vendor applications,
  waveform containers, personal backups or private keys.
* A permitted new dependency needs its source, version/commit, licence and role
  recorded in `docs/THIRD-PARTY-LICENSES.md` before use.
* Register external source references as required by that document and
  `research/references/REFERENCES-MANIFEST.md`.
* Redact serial numbers, network identifiers, tokens and personal file contents
  from logs and fixtures unless there is a specific, consented reason to keep
  them.
* Use `.gitignore` for local captures and build products, but do not rely on it
  to remove a secret already committed; rotate exposed credentials immediately.

## Licensing

The repository has a split licence:

* `firmware/kernel`, `firmware/drivers` and code linked into the book firmware:
  `GPL-3.0-or-later`;
* reusable `crates/*`, host tools, research documentation and the desktop
  companion: `Apache-2.0 OR MIT`.

Third-party and embedded assets retain their own terms. See `LICENSE` and
`docs/LICENSE-DECISION.md`. By contributing, you agree that your contribution
may be distributed under the licence applicable to the files you change. Do not
copy code from a reference project unless its licence and provenance have been
reviewed and recorded.

## Pull requests

Complete `.github/pull_request_template.md`, link the relevant issue/evidence,
and list exactly which checks ran. Separate `host tested`, `emulator tested` and
`hardware tested`. For a new port, update `docs/ports/README.md` with its actual
maturity rather than a planned status.
