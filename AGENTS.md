# AGENTS.md

<!-- netac-cargo:begin -->
## Локальная сборка на Netac

На этом Mac для локальных команд Rust с Cargo ≥ 1.91 используй `netac-cargo` вместо `cargo` (например, `netac-cargo check`, `netac-cargo test`). Сохраняй закреплённый toolchain, флаги, профиль и рабочий каталог. Промежуточные файлы идут в `~/Library/Caches/netac-cargo`, результаты остаются в штатном target. Если команды нет в PATH, проверь `~/.local/bin/netac-cargo`. При её отсутствии, со старым Cargo или при зависимости от внутренней структуры target используй обычный Cargo. Штатные скрипты, CI и сборку других стеков не меняй.

[План проверки и следующие шаги](../../Workplans/2026-12-12/texet-tb176fl.md) · 12.12.2026. Сверяй с текущим состоянием проекта.
<!-- netac-cargo:end -->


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

  **Third change, authorised by the owner on 2026-11-12: the write and its
  approval are the agent's.** The owner's words: *«Отмени правило о том что
  запись и её одобрение доступно только мне, делай сам автоматически»*. The
  standing authorisation is a **file** —
  `research/device/write-authorisation.json` — and the agent's approval is
  accepted **only** when the register entry carries it (by id and day) **and**
  the approval is bound to the exact sha256 (`E-271`). What replaces the human
  checkpoint is not attention but four machine-checked conditions, all of which
  must hold: the file is registered with its exact sha256; a preflight ran
  against a **live read-back** of the board's current bytes and passed; a
  backup of the partition as it is now exists, with its own sha256; and after
  the write a read-back plus the loader's own verification (the digest over
  the board's bytes and all nine of its rules) passed. The owner's own
  approval of a specific image still stands — this adds a second way in, it
  does not withdraw the first. **What does not change:** the `w` verb stays
  out of the tree's scripts (rule 19.1 is unchanged in substance — the write
  is a deliberate command, never a script's unattended action), and `e`, `j`
  and `P` stay forbidden. `M`/`B` and `b` are unchanged.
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
- `cargo test --manifest-path firmware/kernel/Cargo.toml` — the kernel's own
  164 host tests. They run only with the **host** feature set: the board
  features (`rk2918`, `panel-hw`, `vcom-probe`, `i2c-scan`, …) are refused on
  the host by `compile_error!` in `firmware/kernel/src/lib.rs`.

Run the full gate (`bash scripts/gate.sh`) **into a log file**, never through
`| tail`: the script prints each step's verdict as it goes, so a pipe that
keeps only the last lines hides the very step that failed — on 2026-12-04
four failures were invisible that way and the run had to be repeated.
`scripts/git-hooks/pre-commit` already refuses a commit that leaves the
derived documents stale (`docs/INDEX.md`, `docs/PROJECT-INVENTORY.md`, the
browser's mock of the prepared images, the manifest); the fix is the command
the refusal prints.

When a test is added beside an existing one, anchor the insertion **above the
existing test's `#[test]`**, not between the attribute and its function: an
insertion there silently steals the attribute, the old test stops running,
and the count looks unchanged. It happened twice in one session
(2026-12-02, `texet-document-formats` and `texet-reader-app`), and only clippy's
dead-code warning caught the second one.

The first of these is also a git hook, so that it cannot be forgotten:
`bash scripts/install-git-hooks.sh` installs `scripts/git-hooks/pre-commit`,
which refuses a commit while rule 19.1 does not hold. The hook does not
replace the full gate (`bash scripts/gate.sh`), which must pass before
anything is pushed.

## Orchestrator workflow

Planner and reviewer is Codex (`codex` on PATH, ChatGPT subscription). Small edits do not need it.

Before a large task, write it to `docs/task.md` and get a plan:

```bash
codex exec -m gpt-6.2-sol -c model_reasoning_effort="high" -s read-only "Read docs/task.md and the code. Give a plan and acceptance criteria. Do not write code." > docs/plan.md
```

Implement the plan and run `scripts/gate.sh`. Then get the review:

```bash
codex exec -m gpt-6.2-sol -c model_reasoning_effort="high" -s read-only "Review the uncommitted diff and new files against docs/plan.md. List real problems only." > docs/review.md
```

Fix the findings. At most two review rounds, then ask me.
