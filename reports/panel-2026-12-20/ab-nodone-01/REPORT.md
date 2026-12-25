# A->B с сохранённым prev и инъекциями NO-DONE · 20.12.2026 · host-тест ядра

**Изменение.** Один новый host-тест firmware/kernel/src/display/tests.rs
(ab_transition_with_saved_prev_stops_on_injected_no_done, вставлен выше существующего
calibration_stops_at_first_irq_timeout): переход A=base (mode 3 full) -> B, инъекция
NO-DONE на первом ожидании B (3-е в серии, fast) и на среднем (4-е, full).

**Доказательство.** scratch/panel/2026-12-20/offline/ab-nodone-01/: CARD.md, logs/cargo-test.log,
logs/cargo-test2.log, logs/gate-final.log; под-шаг побайтового доказательства: logs/cargo-test3-bytelevel.log,
logs/gate-bytelevel.log; под-шаг панель-pair: logs/cargo-test4-panel-pair.log, logs/gate-panel-pair.log.
Хеш tests.rs: до побайтового под-шага 48a501f0..., после — d0aa6b45..., после панели-pair копии — 81559c76...,
после NO-DONE panel-pair — aa5e8d3e.... Полный набор: 186/186 PASS (дефолт) и 208/208 PASS (--features panel-pair);
scripts/check-mission-rules.sh PASS; netac-cargo check RC=0.

**Установлено.** Стоп-условия держатся: после NO-DONE нет новых ожиданий frame-done
(waits == fail_at), нет повторных GO-импульсов (TOP_CTRL == 2*fail_at, фабрика пульсирует
дважды на кадр), нет записей адресной пары после последнего GO (возврата памяти до DONE — это факт
последовательности записей; heap::reset_to в тест-модели не наблюдался, время жизни памяти
здесь отдельно не проверяется), prev-пара из двух различных буферов и payload A выживают abort. Третий ненулевой адрес
в трассе (2906701824) — буфер другой стадии (code/residue); пара Images соседnia (delta=240000 B).

**Что не доказано.** Фазовая (внутрикадровая) инъекция NO-DONE хост-HAL не моделирует — только
ожидание frame-done; это была бы трассировка IRQ книги. Повторного reset в host-цепочке
стадий нет вовсе (reset — вопрос книги/ui-frame; его NO-DONE покрыт
a_reset_irq_timeout_drives_no_home). Оптическая приёмка не выполнялась.

**Побайтовое сохранение prev (под-шаг 08:27).** Новый тест ab_nodone_prev_bytes_match_expected_frame (tests.rs, выше calibration_stops_at_first_irq_timeout) для обеих инъекций (fail_at=3 fast, fail_at=4 full):
(1) prev (slot 0) побайтово равен 0xFF-филлу сброса — все 240000 байт; host-модель никогда не пишет history-payload, ни одна инъекция не оставила в нём ни байта — сохранение тотальное;
(2) cur (slot 1) побайтово равен pack_image_payload кадра стадии-провала, нарисованного calibration.draw (600x800, SCAN_ROWS 800, pad 0xFF) — pack упавшего кадра завершился до его ожидания, запись не частичная;
(3) первые ненулевые REG 0x24/0x28 совпадают с фактическими указателями обоих буферов;
(4) негативный контроль: копия эталона cur с одним перевёрнутым байтом отличается ровно в одном индексе — сравнение побайтово точное.

**Ограничения побайтового доказательства.** Байты последнего ЗАВЕРШЕННОГО кадра (base при fail_at=3, fast при fail_at=4) в буферах при abort уже не живут: slot 1 перезаполнен pack'ом упавшей стадии, а копии cur->prev в host-модели нет — бортовая семантика «prev = упакованный кадр A» офлайн не воспроизводима; корректность завершённых кадров в их собственных ожиданиях видна только по адресной паре и GO-импульсам этого ожидания. Инъекции — в середине калибровочной цепочки (ожидания 3 и 4 из reader/base/fast/full/differential), а не на чистом A->B: prev на момент abort — сбросный филл, а не кадр A.

**Под-шаг 09:27 — панель-pair: различимость копии current->previous.** Новый тест panel_pair_copy_distinguishable_with_nonwhite_a (tests.rs, выше calibration_stops_at_first_irq_timeout; исполняется в дефолтном host-наборе — модель не требует фичи panel-pair). На реальном хранилище ImagePayloadPair (слоты 0/1 DMA; previous_frame — история тонов remember() — не задействован):
(1) штатный run_panel_pair фиксирует A белым филлом (pattern_b=false -> data.fill(0xFF)); в момент копии prev и cur уже контентно равны, копия — контентный no-op, и её пропуск на штатном пути побайтово неотличим (pair-a: crc_prev = crc_cur = 0xD0A5B096 = сбросный филл). Штатный путь не менялся;
(2) модель с непелым A (паттерн 0x88 + метки 84/100) и отличным B (0x5A) + копия: prev побайтово == байтам A (240000 B) и отличается от филла — копия наблюдаема;
(3) негативный контроль без копии: prev остаётся 0xFF-филлом сброса — отличается от A, пропуск копии ловится;
(4) ситуация штатного пути (белый A): prev == cur с копией и без неё — неразличимо, именно поэтому CRC pair-a сам по себе не доказывает копию.
Граница покрытия: побайтовая корректность копии на штатном пути не проверяема (белый A); модель доказывает различимость механизма. Штатная копия покрыта адресной парой (0x24/0x28 привязаны к тем же слайсам) и CRC pair-b (0x5ED17868). Логи: logs/cargo-test4-panel-pair.log, logs/gate-panel-pair.log (186/186 PASS); tests.rs sha256 81559c76....

**Под-шаг 10:27 — штатный run_panel_pair при NO-DONE (конфиг panel-pair без panel-hw).** Конфигурация доступна на host: panel-pair = vcom-held = ui-frame (Cargo.toml:60–62); новый тест panel_pair_nodone_stops_and_b_not_sent_after_a_fails (tests.rs, cfg all(panel-pair, not(panel-hw))) исполняется через штатный run_experiment и HardwareHal.fail_irq_on. Номера ожиданий привязаны к успешному контролю в том же тесте: контроль гонит три кадра — reset, pair-a, pair-b; waits=3, импульсы GO=6 (по 2 на кадр), записи адресной пары=6 (по 2 на кадр); отображение: reset=ожидание 1, A=2, B=3.
(1) инъекция на ожидании A (2): возврат Err("the panel pair frame did not complete"), waits=2 (после таймаута новых ожиданий нет), GO=4 — кадр A отправлен до своего ожидания, кадр B НЕ отправлен (контрольные 6 минус 2), в журнале есть cue pair-a и нет cue pair-b;
(2) инъекция на ожидании B (3): тот же Err, waits=3 — повтора после B нет (GO=6, а не 8), кадр B был отправлен до своего ожидания (GO=6, оба cue);
(3) инъекция на ожидании reset (1): иной Err("the panel reset failed: pair-a was not driven"), waits=1, GO=2, пары=2, cue нет — пути ошибок различимы.
Модель копии не дублировалась (прошлый под-шаг). Логи с фичами и кодом выхода: logs/gate-panel-pair-nodone.log (--features panel-pair, 208/208 PASS, EXIT=0), logs/gate-default-after-nodone.log (дефолтные фичи, 186/186 PASS, EXIT=0); tests.rs sha256 aa5e8d3e....

**Полный gate (под-шаг 11:41–11:50).** Цепочка прогонов scripts/gate.sh на дереве сегодняшних тестов: (1) tests.rs aa5e8d3e — EXIT=1, первый сбой rustfmt tests.rs:1287 (лог gate-full-aa5e8d3e.log:2715, шаг «kernel unit tests (host)» падает на fmt-проверке внутри check-kernel-tests.sh:73; 9 диффов — только сегодняшние вставки); (2) после `netac-cargo fmt --all` (fb7778a6) — EXIT=1, первый сбой clippy tests.rs:1494 `chunks_exact_mut(ROW)` → `chunks_exact_to_as_chunks` (лог gate-full-fb7778a6.log:2729); исправлено sugerest-формулой клиппи `as_chunks_mut::<ROW>().0.iter_mut()` (семантика та же: 240000 % 400 = 0); (3) после правки (1ed78980) — **EXIT=0, «==> [gate] ALL CHECKS PASSED»**, 62 строки PASS, SKIP-стадий нет (три SKIP-строки внутри прошедших под-скриптов — vendor blob/payload, by design). Kernel-шаг зелёный: fmt clean, clippy `-D warnings` clean, юнит-тесты во всех конфигурациях. Логи: gate-full-aa5e8d3e.log, gate-full-fb7778a6.log, gate-full-1ed78980.log (все с CMD/датой, без конвейера); первый лог сохранён. Итоговый sha256 tests.rs: 1ed78980cb4321af228cf445ad347ceb462bd7659186a28dc3524df7b47ee0f5.

**Следующий шаг.** Аппаратный этап (UART/камера) — по отдельной команде владельца.
