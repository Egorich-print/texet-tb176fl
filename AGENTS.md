# AGENTS.md

Root guide for AI agents working in this repository. Keep changes small and
reviewable. Do not expose secrets, credentials, or private keys in commits,
logs, or documentation.

## Project

teXet TB-176FL bare-metal reader environment (Rust 2024, ARMv7-A). Read
`README.md` and `docs/MISSION-STATE.md` for status. Licence: `Apache-2.0 OR
MIT` (see `docs/LICENSE-DECISION.md`).

## Hard constraints

- No destructive flashing: never invoke destructive `rkflashtool` verbs
  (`w`, `j`, `P`, `e`, `M`, `B`, `b`). Recovery docs: `docs/flashing/RECOVERY-PLAN.md`,
  `docs/flashing/IRREVERSIBLE-FAILURES.md`.
- No secrets: no plaintext credentials, no TLS verification weakening, no
  diagnostic listeners by default.
- Keep kernel crates dependency-free (`scripts/check-firmware-portability.sh`).
- Do not modify vendor blobs / proprietary artefacts (excluded by
  `docs/THIRD-PARTY-LICENSES.md`).

## CI gate

Before declaring a change complete, run:
- `scripts/check-mission-rules.sh`
- `cargo test` (host crates) and `cargo check` for touched crates.
