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

  **One exception, authorised by the owner on 2026-11-09:** a single RAM boot
  may use `M` and `B` — the kernel image into device RAM, and the jump to it.
  Those two verbs write **no flash** and install nothing: the board's own
  factory bootloader (already in flash) does the work, and a power cycle
  brings the book back. The experiment is scripted and run once
  (`docs/flashing/RAM-BOOT-BRIEF.md`); `e`, `w`, `j`, `P` stay forbidden
  without exception, and `l`/`L` are not used — they would install a loader
  that cannot serve `M` and `B` (`E-220`).

  **Second exception, authorised by the owner on 2026-11-10:** the verb `b`
  (`RESETDEVICE` — a reset of the SoC) may be used, and **only** through
  `scripts/loader-reset.sh`. It writes **no flash byte**, loads no image and
  installs nothing: it hands the board back to the loader's own start-up, and
  what happens next is the loader's decision, not ours
  (`research/boot/RESET-VERB-SEMANTICS.md`, `E-258`). It is the hands-free
  way to re-run the boot after a write. `e`, `w`, `j`, `P`, `M` and `B` stay
  forbidden without their own exception, and `l`/`L` are still not used.
- No secrets: no plaintext credentials, no TLS verification weakening, no
  diagnostic listeners by default.
- Keep kernel crates dependency-free (`scripts/check-firmware-portability.sh`).
- Do not modify vendor blobs / proprietary artefacts (excluded by
  `docs/THIRD-PARTY-LICENSES.md`).
- **A board image is built only by `scripts/build-board-image.sh`.** The
  kernel's own `firmware/kernel/.cargo/config.toml` links the **QEMU
  model**, whose `ORIGIN` is 0; the board's `linker/board.ld` is selected by
  `RUSTFLAGS`, which **replaces** the config's `rustflags` rather than
  adding to them. A build without it produces a well-formed image whose
  every absolute address is 16 MiB too low — the stack pointer lands outside
  DRAM, the first store stalls the CPU on the bus, and the board hangs
  **in silence** (`E-266`, `research/boot/BOARD-LINK-BASE.md`). That is how
  the fourth write failed. `scripts/ram-boot-image.py --board` refuses such
  an image, the gate builds and checks the real one, and
  `scripts/board-write-preflight.py` checks the file about to be written.
  Do not link a board image by hand, and do not reuse the release ELF from
  the default target directory — the QEMU smoke test overwrites it.
- **A console capture is read as *lines*, never as a raw log.** The adapter's
  reads are ~40 bytes, so a console **line** spans several chunks — the
  board's own panel report is ~140 characters, and its price (`per-phase=`)
  sits at the **end** — and the log's searchable text is cut at every
  boundary. On the board's own capture that string appears **zero** times in
  the raw log, while the number is there, whole (`E-314`). Rebuild the lines
  first (`scripts/capture_lines.py`) and read those
  (`scripts/session-report.py`). Never `grep` a capture log for a number the
  board printed: a lost number that reads as *absent* is worse than a
  loud one.

## CI gate

Before declaring a change complete, run:
- `scripts/check-mission-rules.sh`
- `cargo test` (host crates) and `cargo check` for touched crates.

The first of these is also a git hook, so that it cannot be forgotten:
`bash scripts/install-git-hooks.sh` installs `scripts/git-hooks/pre-commit`,
which refuses a commit while rule 19.1 does not hold. The hook does not
replace the full gate (`bash scripts/gate.sh`), which must pass before
anything is pushed.
