# Реорганизация 20 декабря · границы проверки

Сравнивать с рабочими копиями scratch/reorg.2FOI4u/base, не только с HEAD. [Карта](EXPERIMENTS.md) · [План](plan.md). Отдельно проверять файлы вне индекса и факт завершения gate. Архивные ссылки ниже относятся к состоянию Board77, не к текущим строкам.

Независимый разбор действующей сессией проверяющего, не запуск Codex CLI: восемь тел модулей без найденного изменения логики; совпали списки 183 + 279 + 35 тестов. Исправления по ревью: создать scratch для самотеста; не требовать существования выходного файла при генерации; считать байты через sum; отделить промежуточный layout от split.layout. Полный лог после правок: scratch/reorg.2FOI4u/gate-final.log, проверять конечный статус, не только наличие файла.

## Архив · Review — Board77 pre-write

**Hold the Board77 write. The saved preflight does not satisfy the live-byte check.**

1. **Blocker — Preflight never checks the live partition contents.** The fresh 16 MiB dump and the backup have matching SHA-256 hashes, but the saved preflight predates the fresh dump and its rollback check only inspects file size. The standing authorization requires a passing preflight against the board’s current bytes. [Backup check](../scripts/board-write-preflight.py#L479) · [Authorization](../research/device/write-authorisation.json#L11)
2. **Blocker — The post-write verifier leaves the partition tail unchecked.** Even with `--whole-partition`, the verifier accepts a dump as short as the image and compares only the image range. A truncated dump or a write that altered bytes beyond the image can pass. The plan requires a whole-partition comparison against the intended result. [Session script](../scripts/session-after-write.sh#L149) · [Read-back verifier](../scripts/boot-readback-verify.py#L309)
3. **Reset-to-Home coverage misses the board path.** The host UI test bypasses the real reset register and IRQ loop. The standalone driver test uses a synthetic LUT and ends before Home. Neither proves the mode-5-to-mode-3 handoff or that a reset IRQ timeout blocks Home and reaches safe-off. The real-table test checks page counts but never asserts the required CRC `0xe3a9302a`. [Host reset branch](../firmware/kernel/src/display.rs#L934) · [Driver test](../firmware/drivers/src/lib.rs#L865) · [LUT test](../firmware/kernel/src/display.rs#L1841)
4. **Home timeout emits conflicting verdicts.** The UI path reports `NO-DONE`, but the board wrapper still prints `panel: frame done` and returns success because `reader.mode` remains populated after the timeout. The wrapper reaches teardown, but its completion marker is false. [Home verdict](../firmware/kernel/src/display.rs#L1493) · [Board wrapper](../firmware/kernel/src/panel_hw.rs#L561)
5. **A reset error can hide a safe-off failure.** The power wrapper attempts both shutdown calls, then returns the reset error before inspecting either shutdown result. A failed VCOM power-off can therefore disappear from the bench record. [Power teardown](../firmware/kernel/src/vcom_hw.rs#L2423)

### Resolution before the replacement write

- Require a new 16 MiB live read immediately before the final official preflight and compare it byte-for-byte against the hashed 16 MiB rollback backup. After writing, require a full 16 MiB read-back, loader verification of the image range, and byte-for-byte equality with the backup outside that range. The image has no ramdisk, so the ninth (conditional ramdisk placement) rule is inapplicable.
- The UI tests now use the real driver loop with the board container: white pair, three RST pages, then Home mode 3, plus an IRQ-timeout case with no Home. The decoded RST CRC is pinned to `0xE3A9302A`.
- The board reports `frame done` only on a completed frame; failure propagates through safe-off. Both shutdown errors are logged independently before returning the original frame error.

## 18 Dec — v91p review (Astra High)

Do not print page snapshots after a failed drive: this delays safe-off. Fixed
by requiring success on reset and breaking before reporting on Home. Neither
the first rejected build nor an unverified image is eligible for the bench.

## Виртуальная читалка для компьютера

В Chromium проверены касание экрана с пересчётом координат, открытие четырёхстраничной книги, кнопка следующей страницы, клавиатура, меню чтения и подсветка. Добавление локального файла проверено на отдельной сессии. Хост-тесты прошли. Codex CLI для проверки изменений не запустился из-за доступной только для чтения файловой системы, поэтому проверки кода и интерфейса выполнены в текущей сессии.
