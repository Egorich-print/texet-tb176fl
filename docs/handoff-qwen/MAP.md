# teXet TB-176FL · карта проекта для следующей серии

[Цель для вставки](GOAL.md) · [Стенд и OEM](BENCH.md) · [Исходная сводка v92](../../reports/home-v92-2026-12-18/REPORT.md) · [Журнал](../../research/eink/PANEL-NOISE-2026-12-17.md)

Снимок 19.12.2026, main aa912fc до добавления этой папки. 1 092 файла в Git, из них 151 Rust. Важнее всего различать три вещи: модель на компьютере, байты образа и фотографию панели. У каждой свой источник истины.

## Начни здесь ночью

Локально: scratch/panel/STATE.md → scratch/panel/2026-12-19/v92/run-95/live/ → [ночная проверка](BENCH.md#night). Номер следующего запуска — 96, если не было более поздних записей. Результат ночной смены — scratch/panel/MORNING.md.

## Где искать

~~~text
texet-tb176fl/
├── docs/handoff-qwen/      GOAL — задача · MAP — маршруты · BENCH — стенд
├── apps/                   запуски на компьютере
│   ├── simulator-cli/      документ → страницы, регионы и фазы обновления
│   ├── ui-harness/         экран → PGM и контрольная сумма
│   └── desktop-companion/  отдельное настольное приложение
├── crates/                 общая логика и аппаратная платформа
│   ├── reader-app/         сценарии, библиотека, действия
│   ├── ui-model/           состояние интерфейса
│   ├── ui-render/          отрисовка экранов
│   ├── eink-raster/        текст и пиксели
│   ├── eink-simulator/     модель предыдущего и нового кадра
│   └── platform-rk29/      EBC, DSP RAM, питание, тактирование
├── firmware/               код платы
│   ├── drivers/            последовательность страниц и обработка ошибок
│   └── kernel/             ядро, UART, консоль, loader, дисплей
├── tools/                  firmware-extract/ и kernel-recover/ — работа с OEM
├── scripts/                сборка платы, проверки, UART, резервирование
├── tests/                  fixtures/ — входы · golden/ — цифровые эталоны
├── research/               история знаний
│   ├── device/             реестр образов и допуски
│   ├── factory-firmware/   оригинал и извлечённые компоненты
│   └── eink/               эксперименты, модели, таблица прогонов
├── reports/                результаты конкретных исследований
│   ├── panel-2026-12-17/   v91/ → v91p/ → v92/; часть файлов только локально
│   ├── v92-audit/          oracle.py, check.py, map.html, сводки
│   └── home-v92-2026-12-18/ выводы и варианты следующей проверки
├── graphify-out/           производный граф, локально
├── scratch/                частные рабочие данные, игнорируется Git
└── target/                 пересобираемые результаты и часть старых опытов
~~~

## Маршруты от симптома к коду

| Вопрос | Первые места для проверки |
|---|---|
| Так ли выглядит Home ещё до EBC? | [UI harness](../../apps/ui-harness/src/main.rs), [контрольные суммы](../../tests/golden/ui/screens.fnv), затем именно home-expected.pgm своей сборки и две плоскости. |
| Почему адреса меняются только после ACK? | [display.rs:463](../../firmware/kernel/src/display.rs#L463), [display.rs:1191](../../firmware/kernel/src/display.rs#L1191), [drivers:283](../../firmware/drivers/src/lib.rs#L283), вызовы :662 и :689, [регистры EBC](../../crates/platform-rk29/src/ebc.rs). Начни с тестов drivers:1110 и display:4116. |
| Завершился ли вывод и сняты ли питания? | [panel_control.rs:116](../../firmware/kernel/src/panel_control.rs#L116), [vcom_hw.rs](../../firmware/kernel/src/vcom_hw.rs), [bringup.rs:258](../../crates/platform-rk29/src/bringup.rs#L258) и :717. IRQ, состояние PMIC и чтение CLKGATE3 — разные проверки. |
| Как снова попасть в loader? | [main.rs:1017](../../firmware/kernel/src/main.rs#L1017) и :1030–1037, [loader_reboot.rs](../../firmware/kernel/src/loader_reboot.rs), [процедура](../../docs/flashing/DEVICE-SESSION.md#L187). |
| Как выглядело обновление? | [Карта EBC](../../reports/v92-audit/map.html), [строки 94–95](../../research/eink/PANEL-RUNS-2026-12-17.tsv#L94), локально v92/live/{panel.txt,compare.txt,home.png,stages.mp4}. |
| Сеть и сон | [Идентификация модуля](../../research/unknown-aspects/WIFI-CHIP-IDENTITY-DEEP.md), [варианты Wi-Fi](../../research/network/WIFI-HARDWARE-OPTIONS.md), [контракт сна](../adr/0022-power-states-and-sleep-contract.md), [наблюдения v89](../../research/eink/PANEL-NOISE-2026-12-17.md#L611). |

## Граф и инвентаризация

[Интерактивный граф](../../graphify-out/graph.html) и [отчёт](../../graphify-out/GRAPH_REPORT.md) открывай локально. Graphify: 578 файлов на входе AST, 124 без выделенных символов. 9 638 узлов, 21 597 связей, 357 сообществ; 664 связи выведены косвенно. Граф кода и Cargo не заменяет [опись Git](../PROJECT-INVENTORY.md) или [указатель документации](../INDEX.md). В него могут попасть и локальные скрипты. Выводы проверяй в указанном файле и строке.

Для MCP graphify задавай project_path равным абсолютному корню проекта. У query_graph укажи seeds с путём файла, depth=1–2, token_budget=600–1200. Уточняй через get_node, get_neighbors, shortest_path, affected и graph_stats. При изменениях кода обновляй локально:

~~~bash
graphify extract . --code-only --cargo --force && graphify cluster-only .
~~~

19.12 в Корзину перенесено 7,07 ГиБ в шести каталогах: target/debug/{build,incremental}, target/armv7a-none-eabihf/debug/incremental, firmware/kernel/target/aarch64-apple-darwin/debug/{build,incremental}, firmware/kernel/target/armv7a-none-eabihf/debug/incremental. После очистки в обоих target не осталось .o. Первая сборка может занять больше времени. Общий кэш netac-cargo, архивы и целые target не чистили.

## Порядок новых данных

Для каждого фактического запуска создавай отдельный scratch/panel/<дата>/<версия>/run-<номер>/ с подпапками board/ (stamp, образ), model/ (предсказания, эталон и плоскости), live/ (UART, резервные копии, read-back, камера), checks/ (логи), result/ (сравнения). Во время повтора используй новый номер и ссылку на неизменный SHA. Рядом веди короткий STATE.md: текущий SHA, режим книги, исправность возврата, последняя проверка и следующее действие. Переноси публикуемые выводы в reports/ отдельным отчётом, а не копированием рабочего каталога.
