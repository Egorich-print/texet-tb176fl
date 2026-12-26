# 20 декабря · офлайн-разделение

База main 989c4a9, 10 staged (в т.ч. MM: display.rs, main.rs и два реестра). SHA256 git diff --cached --binary: 8d5e4a9c49da24a0ee5840ae5f3c6d31b77f7139082b800afa6d20cd10f716a5; unstaged до task: 5a7c0c956244b00c22bcda18a9351a150863f7f86387e4021c4993c4dd4561be. Не смешивать с HEAD.

По независимому совету действующей сессии проверяющего (не прямой CLI):
1. Сверить lstat без обхода ссылок с тремя множествами Git -z. Ошибки, пропуски и переменные кеши отдельно. Fixture: пробел, битая ссылка, отсутствующий tracked.
2. Сохранить исходники и тесты до переноса. Выделить Rust mod по ответственности, сравнить тела, cfg, тесты, пути макросов, host/ARM и board ELF. Не менять питание, DMA, NO-DONE и восстановление.
3. Проверить ссылки, производные, полный gate в файл и внешнее ревью. Старый индекс не перезаписывать, новые файлы учитывать отдельно.

## Архив · 13 Dec implementation plan — UI and first readable Home

**Baseline:** `68589b0` (`docs/task.md:1`). Offline only. Preserve historical hardware evidence and the original goldens.

1. **Inventory before redesign.** Capture host screens and overlays with `apps/ui-harness/src/main.rs:69` and `:123`; inventory firmware boot Home and interactive reader paths in `firmware/kernel/src/panel_hw.rs`, `display.rs`, and `reader.rs`. Classify reproduced defects separately: layout, typography/rasterization, dirty refresh, or driver. Render 2–3 Home directions through the production renderer. The root agent records the choice before applying it across screens and edge states. Keep rendering and hit targets aligned through `crates/reader-app/src/lib.rs:958` and `:2431`.

2. **Verify frames and transitions.** Extend the hash check (`apps/ui-harness/src/main.rs:228`) with pixel-by-pixel 600×800 baseline diffs and host/firmware parity for identical inputs. Verify 4-bit packing independently, including nibble order, orientation, stride, and white padding (`crates/platform-rk29/src/ebc.rs:209`). Replay real key and pointer actions on persistent simulated glass: Home→Library→Reader→menu→back, including empty lists, long Cyrillic titles, and missing status. Report changed pixels, dirty regions, refresh modes, and stale pixels. Review screenshots before updating `tests/golden/ui/screens.fnv`; record heap high-water and image-size deltas.

3. **Separate DDR hypotheses from panel evidence.** Extend `tools/kernel-recover/ddr_model.py:100` and `:147` with distinct asymmetric history/current buffers, swapped bases, remainder-only changes, out-of-slot reads, and LUT fixtures that distinguish ordered gray pairs and page endings. Require exact expected samples and retain negative controls. Report indistinguishable address aliases and unverified DSP/optical behavior explicitly (`:209`).

4. **Gate the held candidate.** Trace `firmware/kernel/src/{lib,main,panel_hw,display,vcom_hw}.rs` and extend recording/fault tests (`firmware/kernel/tests/vcom_hw.rs:1539`). Require reset completion before Home, code 173 and PGOOD checks before GO, no VCOM programming or UART bypass, and no further GO plus attempted safe-off on faults. Only then prepare a single-pass held UI candidate via `scripts/build-board-image.sh:163`; record the stamp, SHA-256, host reference, and stop/rollback plan. Register provenance is not a voltage measurement or authorization.

**Offline acceptance:** Reviewed frame/transition evidence and resource deltas; DDR and held fault assertions pass; host tests/checks, both kernel test configurations, ARM Clippy `-D warnings`, QEMU, companion, mission checks, and full `scripts/gate.sh` log. Use `netac-cargo` serially, including children via local `PATH`. Report skips as blockers; log independent review and fixes, at most two rounds.

**Hardware remains STOP.** Only a user-assessed, lit, cue-matched photo showing **ЧАСЫ, НЕДАВНИЕ, БИБЛИОТЕКА** proves readability. No files changed or checks executed during planning.

Codex Sol 6.2 High via MCode (chatgpt-router).

---

# Fixed held VCOM — Codex Sol High via MCode, 2026-12-12

 отдельный opt-in `vcom-held` для Board92 reset→Home. Архивный `VCOM1=0xAD`, `VCOM2=0x00`, `PGOOD=0xFA` до программирования обосновывает ожидаемый код 173, но не подтверждает нынешнее состояние платы или физическое напряжение. Обычный путь поднимает EEPROM `PROG` даже без свипа (`target/night-repeat-audit/REPORT.md:16–18`).

1. **Флаги и совместимость.** В `firmware/kernel/Cargo.toml`, `src/lib.rs` и `scripts/build-board-image.sh` разрешить режим только явным флагом для board `ui`; записывать его в stamp. Требовать 1730 мВ с датированным `TEXET_VCOM_SOURCE`, не выдавая код за замер. Отклонять `vcom-probe`, `vcom-sweep`, `TEXET_VCOM_SWEEP`, I²C scan/early observe и QEMU. Первый контроль — один reset→Home, `TEXET_REPEAT=1`; обычные сборки не менять. В `main.rs:1011` отключить для этого режима UART-команду `vcom hold`: она тоже программирует PMIC.

2. **Питание и проверка.** В `firmware/kernel/src/vcom_hw.rs:2433` сохранить штатные PMIC power edge, паузу и `ENABLE 0x00→0x20→0xAF`, но исключить `program_vcom` и его повторный GPIO-цикл. Не использовать диагностический `rail_ready` как допуск: он может переписать ENABLE и не возвращает ошибку. Проверять чтением все 9 бит кода и `(PGOOD & 0xFA)==0xFA` до `panel.power_up`, затем после обязательной выдержки непосредственно перед первым GO reset и Home (после staging в `display.rs`/`firmware/drivers/src/lib.rs:604`). Важно: `boot_state_ops` уже опускает активный-низкий GPIO186, а PMIC `power_edge` поднимает GPIO209. Это не «все GPIO выключены до проверки». Если требуется именно это, допуск блокируется до подтверждения отдельной последовательности, сохраняющей доступ к PMIC.

3. **Аварийный выход.** Любая ошибка чтения, кода, PGOOD, выдержки или кадра останавливает дальнейший GO без перепрограммирования. После частичного запуска — попытка штатного `0x6F→выдержка→0x4F`; если I²C отказал или PMIC ещё `NotReady`, предусмотреть аварийный GPIO217 low без повторного включения. Затем обязательно `tear_down` панели. Сохранить первичную ошибку, отдельно сообщить ошибки выключения; не полагаться на unwind.

**Приёмка на хосте:** записывающие I²C/GPIO/EBC тесты доказывают ноль записей VCOM1/2 и правильный порядок проверок и GO. Инъекции отказов на обеих проверках, при частичном старте, выключении, нехватке памяти, ошибке геометрии и IRQ timeout подтверждают отсутствие дальнейшего GO и попытки обоих выключений. Успешная трасса сохраняет Board92 waveform, DMA-пару, геометрию и CRC; запрещённые сочетания флагов отвергаются, обычные трассы не меняются. Тесты, сборки и устройства не запускались; оптический результат остаётся неизвестным.


## Previous plan

# Plan — factory reset before Home

Use one board UI revision to run **OEM mode 5 over the full panel, then mode 3 for Home**. Make Home conditional on completion of the entire reset waveform. Use a white DMA image as the starting reference and use the same-cycle camera capture to establish whether the glass actually cleared.

### What the trace establishes

- **Mode 5 uses the same paired-image engine as mode 3.** The OEM writes the previous image to `0x24` and the current image to `0x28`. Mode 5 selects DSP group `0xD8030000` and LUT slot 1 (`0x91`, RST expansion). At 22 °C the board container decodes to 157 phases, 10,048 bytes, and vendor CRC `0xe3a9302a`. The OEM completion handler schedules another page while phases remain, so this band runs **64 + 64 + 29**. The current board path stages only page zero. [OEM LUT dispatch](../research/eink/EBC-PHASE-TABLE.md#L29) · [Board staging](../firmware/kernel/src/panel_hw.rs#L324)
- **Board76 is the mode-3 control.** The reconstructed UART shows 54 phases in 636 ms at 72 MHz, both sampled mux fields at function 1, and the previous/current addresses `0x6137A7C4` and `0x613BC1C4`. The OEM requests 80 MHz and uses a 600 × 800 visible window with 600 packed rows of 448 bytes each, including 48 bytes of white padding per row. Keep Board76’s clock, scan, mux and rail settings for this revision. The optical effect of RST on this unit remains open, and the later loader photo cannot establish what appeared during the Home interval. [Board76 bench report](../reports/board50-2026-12-07/REPORT.md#20-board76-the-mux-applied-and-the-glass-did-not-answer-2026-12-09) · [Image packing](../crates/platform-rk29/src/ebc.rs#L209) · [OEM clock setup](../crates/platform-rk29/src/bringup.rs#L776)

Mode 5’s IRQ table entry at factory file `0x19B81C` selects `0x19B8A0`: if the remaining count at `+0x04` is nonzero it schedules work at `+0x264`, entering `0x19A7BC`. Otherwise it clears the page index and completes the update. The continuation at `0x19AA6C` leaves the image pair alone. Its first TOP write preserves the running GO bit (`0x19AB1C`–`0x19AB74`, `0x19ABFC`–`0x19AC60`); the final page clears DSP bit 27 even when exactly 64 phases remain.

REA Reverse Engineering confirmed the IRQ byte read and nonzero branch on an ELF wrapper over the unchanged OEM bytes (file slice `0x19A000..0x19C000`, vendor VAs preserved). The branch observation at `0xC05A38A8` is evidence `ev_b384c5027f9b4f0371d03a0b0a51977a84c5180cc3485f338004aff6f596c067`; the 64-phase decrement at `0xC05A2B80` is `ev_068d59b30eb3dc23f651c93dfe2169fe95ba4bc27fec2beb34b5e7f44a3c666e`. These are static observations, not panel results.

### Plan

1. Add the reset at the board’s `ui-frame` entry point. Reuse the two packed image buffers, initially filled with OEM pool white (`0xFF`). Validate the full physical span of both DMA buffers before issuing GO. The current `img=ok` check covers the separate code buffer. After reset completion, retain the white previous image and pack Home into the current image. [DMA reporting](../firmware/kernel/src/display.rs#L1106)
2. Reuse the RST decoder, DSP aperture writer, bounded IRQ wait and power wrapper. Select the LUT from the board container at the run’s temperature. Keep the image pair stable across pages, acknowledge each fresh completion before staging the next page, and report reset completion after the final acknowledgement. Propagate failures through safe-off and gate the Home completion marker on Home’s own successful refresh. [Frame endings](../research/eink/EBC-FRAME-ENDING.md#L126) · [Power teardown](../firmware/kernel/src/vcom_hw.rs#L2420)
3. Run mission rules, host and kernel tests, touched-crate checks, and the full gate into a fresh log. Review the final diff and build through `scripts/build-board-image.sh`. Register and approve the exact SHA-256, hash a fresh live partition backup, and pass preflight against the live bytes. Make one deliberate write, then verify the whole-partition read-back against the intended image and the loader’s digest and the complete loader-rule check. [Device session procedure](../docs/flashing/DEVICE-SESSION.md#L190)

### Acceptance criteria

- A recording HAL proves full-window geometry, paired DMA addresses, and mode 5 before mode 3. At 22 °C it verifies the reset fingerprint and the `64 + 64 + 29` sequence, with the whole-page ending on the first two pages and the count ending on the last. Cover the exact-64 final-page boundary and retain the mode-3 and QEMU regressions.
- Missing or invalid LUT data, invalid DMA spans, stale status and a timeout on any reset page prevent Home from starting and exercise safe-off. A Home timeout produces an explicit failure. Non-UI and non-board paths retain their existing behavior.
- One boot yields time-aligned UART and images or video for baseline, post-reset before Home, and post-Home. Rebuild the UART lines before extracting timings. Compare the same panel areas for USB lettering and stripes. Record Home as readable only when the image shows readable Home content. Record an inconclusive or failed visual result explicitly.
- Commit and push the verified project changes and bench record, excluding `AGENTS.md`, proprietary binaries and private camera backgrounds.

This was a read-only review of the task, source, and available bench evidence.

## 18 Dec 2026 — v91p and v92 (Sol High plan, operator integration)

1. Cross-check OEM packing, clock and register arguments, IRQ, phase counts,
   power and shutdown. Simulate the original ARM offline with explicit stubs.
2. v91p: use real Home rather than a new pattern (marker controls already in
   v75–85). Record successful rail reads and per-page status. Read only known
   EBC configuration registers before the ending and after ACK/clear. Never
   probe the LUT, LINE_COUNT or unqualified MMIO. No UART in GO → DONE.
3. Test missing/dropped words, stale IRQ, timeout, lost geometry, power refusal;
   verify the two planes, normal write sequence and actual lit PHOTO home.
4. v92 must contain a demonstrated compatible OEM correction, not just a rename.
   Compare the actual values with the oracle and v91p. Keep shutdown independent.
5. For each image: board builder, strict gate, review, exact approval, backup,
   independent live preflight, one manual write, full verified read-back,
   ≤ 3 min silent camera and reconstructed UART lines. No commit/push.

---

# Виртуальная читалка для компьютера

Один процесс Rust держит `ReaderApp`, кадровый буфер и модель E-Ink. Использовать `Input::Pointer` и `Input::Key` для переходов. Скрипт на Python открывает окно в браузере и передаёт события через локальный адрес. Стартовать с карты, разрешить добавить локальные книги аргументами. Проверить клики, клавиши, меню, перелистывание и штатную CLI-команду. Codex CLI в этой среде не смог создать сессию на доступной только для чтения файловой системе.
