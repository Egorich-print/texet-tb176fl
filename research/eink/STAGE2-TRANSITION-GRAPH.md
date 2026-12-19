# Stage 2 — граф переходов, ввод и план ночной автоматизации (проверено по коду)

Дата: 19.12.2026 (ночная офлайн-подготовка к этапу 2 GOAL). Все cite проверены локально.

## 1. Граф переходов (модель Navigator) — вся нужная последовательность выразима

Экраны (ui-model/src/lib.rs:55 `enum Screen`): Home, Library, Reader, Search, Notes,
Settings, Files, Network, Remote, SystemInfo, Diagnostics, Firmware, Developer.

Navigator (ui-model/src/navigation.rs):
- `go(screen)` (:138) — пуш в стек (STACK_DEPTH), `Action::Goto`; `back()` (:160) — поп.
- `pointer(x,y)` (:181) — хит-тест по модели. `Panel::Page`: левая треть = `PreviousPage`,
  средняя треть = `Menu`, правая = `NextPage`. Списки (DocumentList и др.) = `Activate`.
  Шорткаты: LibraryShortcut→Library, SystemFunctions→Settings, DeviceState→SystemInfo,
  TerminalShortcut→Developer, RemoteShortcut→Remote.
- `key(key,items)` (:236): Back→back(), Ok→Activate, Up/Down→focus, Left/Right→
  Previous/NextPage (только Screen::Reader).

Последовательность GOAL §2 выразима: Home →(LibraryShortcut)→ Library →(DocumentList
activate / go(Reader))→ Reader →(Page правая треть / Key::Right)→ следующая страница →
( Page средняя треть / Menu)→ меню →(SystemFunctions)→ Settings →(back())→ Home.

## 2. Ввод в текущей прошивке — ГЛАВНЫЙ ГЭП этапа 2

- `reader-app::handle(Input::Pointer{x,y} | Input::Key(k))` существует (crates/reader-app/src/lib.rs:958)
  а смысл решает модель (nav.pointer/key). Но:
- **kernel НЕ имеет touch-драйвера**: firmware/kernel/src/main.rs:883-885 — «The touch
  controller has not answered: there is no touch driver», `boot.mark(Milestone::InputProbe,
  "skipped:no-touch-driver")`. Touch-контроллер (Cypress CYTTSP, platform-rk29/touch.rs)
  смоделирован, но в boot-пути kernel не опрашивается.
- **Нет цикла ввода**, кормящего `reader-app.handle(Input)`: в main.rs/reader.rs нет ссылок
  `Input::`/.handle(/Pointer/Key (в reader.rs только `autosave`, :125). kernel РЕНДЕРИТ
  кадры (Home), но не обрабатывает ввод.
- Вывод: переходы экрана нельзя вести физическим touch ночью (драйвера нет) и нет UART-инъекции.

## 3. План этапа 2 (goal-санкционированный: «сначала допустима автоматическая смена кадров»)

1. **Auto-advance диагностическая сборка**: вариант ui-frame, который по таймер/секвенции
   программно вызывает `nav.go(...)` / `handle(Input::Pointer{...})` через всю последовательность
   (§1) и рендерит каждый экран, с отдельной UART-меткой на переход (`screen=<name>`). Физический
   ввод не нужен. Одна сборка, детерминированный порядок.
2. **Отдельно доказать реальные события ввода**: после auto-advance — завести touch-драйер
   (опрос Cypress по IRQ 102 / GPIO 2) ИЛИ инъекцию Key, и повторить один переход реальным вводом
   (compare: реальное событие vs auto-advance дают один кадр).
3. **Остаточное изображение** (переиспользовать run-95 sensitivity): для каждого A→B снять B сразу
   после A, B после полной очистки, B→A, контроль B→B; области верх/центр/низ; вычесть
   локальный фон, нормировать на контраст ч/б. Пороги обнаружения (run-95): ≥0.01 контраста
   на flat-фоне, ≥0.05 при полосе; ложные срабатывания ~3.1% (μ0+3σ0, ≥6 кадров, медиана).
4. Доказать, что фикс геометрии 800 не испортил Home (сверка сэтапом 1 checklist).

## 4. Гэпы перед физическим.stage-2

- G1: touch-драйер в kernel boot (опрос Cypress) ИЛИ auto-advance-секвенция в ui-frame.
- G2: UART-метка на каждый переход (имя экрана + момент) для привязки к видео/кадрам.
- G3: протокол «B после очистки» (полоса/очистка между кадрами) — нужна явная clear-команда в
  auto-advance-сборке.
- G4: замеры остатка по трём зонам (верх/центр/низ) — region-маска под layout §1 (низ 667-800
  сейчас зона дефекта тёмного низа, там будет доминировать остаток).

Статус: граф переходов и ввод проверены по коду; этап 2 готов к планированию, но требует
auto-advance-сборки (G1-G3) — Физический прогон только после принятого Home (этап 1).

## 5. Реализация auto-advance-сборки — точные hook-точки (проверены по коду)

Kernel уже рендерит любой экран и переключает экраны; auto-advance — обёртка
существующих вызовов в цикл по последовательности под diagnostic-фичей (default
Home-путь не трогаем, гейт остаётся green):

- Переключение экрана: `app.go_to_screen(Screen::X)` (метод ReaderApp; уже зван
  main.rs:757 для Home). Смена страниц в Reader — `app.handle(Input::Pointer{x,y})`
  по координатам Panel::Page (правая треть = NextPage) либо `handle(Input::Key(Key::Right))`.
- План + рендер кадра: `display::render_and_plan(&app, panel_geometry(), temperature_c)`
  (main.rs:789/791) — рендерит ТЕКУЩИЙ экран app.
- Привод панели: `display::drive_panel_with(&app, temperature_c, waveform)` (main.rs:822).
- Отчёт: `report_refresh(&mut w, "", &panel.reader)` (main.rs:827).
- UART-метка перехода: печатать `ui: screen=<title>` + номер фазы перед каждым drive
  (формат уже есть: main.rs:760-764, `ui: screen=` + `app.screen().title()`).

Псевдо-цикл (под фичей `ui-autoadvance`):

    for (screen, action) in [Home, Library, Reader, Reader+NextPage, Reader+Menu, Settings, Home]:
        применить действие (go_to_screen или handle(Pointer/Key))
        напечатать "ui: screen=<title> phase=<i>"
        render_and_plan(app); drive_panel_with(app); report_refresh
        для «B после очистки»: drive белого кадра (очистка) перед следующим screen

G1-G3 закрываются этой обёрткой; G3 («B после очистки») — явный white-drive между A
и B. Сборка опциональна (фича), default Home-поведение не меняется — гейт green.

## 6. Reader-разметка и зоны остатка этапа 2 (проверено, функция layout)

Все экраны (кроме Home) — одна body-панель `Rect(MARGIN, top, body_w, body_h)` =
`Rect(16, 80, 568, 704)` (Reader: ui-model/src/lib.rs:381-388; top=HEADER_HEIGHT+GUTTER=80,
body_h=800-(80+MARGIN)=704, body_w=600-2·MARGIN=568). `SystemHeader Rect(0,0,600,64)` — всегда сверху.

Reader `Panel::Page` = Rect(16, 80, 568, 704): x 16..584, y 80..784. Переворот страницы
(navigation.rs pointer(), third=568/3=189):
- PreviousPage: x < 205 (левая треть)
- Menu: 205 ≤ x < 394 (средняя треть)
- NextPage: x ≥ 394 (правая треть)
- y тапа — любой в 80..784 (напр. центр y=432).

Точные координаты для auto-advance `handle(Input::Pointer)`:
- следующая страница: Pointer{x:500, y:424}; предыдущая: Pointer{x:100, y:424}; меню: Pointer{x:300, y:424}.

**Реализованный тур (v98, `ui-autoadvance`, firmware/kernel/src/main.rs):** на bare-metal
без SD-карты Reader недостижим (Goto(Reader) без книги редиректится в Library), поэтому
тур ходит Home ↔ Library:
- Home → Library: `Pointer{x:154, y:725}` — центр панели БИБЛИОТЕКА
  (LibraryShortcut Rect(16, 667, 276, 117), layout() при MARGIN=16/GUTTER=16/HEADER=64);
- Library → Home: `Input::Key(Key::Back)` (nav.back() popping stack);
- 4 шага, каждый с `render_and_plan` + `drive_panel_with` и строками
  `ui: screen=…` / `autoadvance: step=N frame=…` / `transition panel: …`.
Дополнительные доступные переходы Home (не в туре): УСТРОЙСТВО
(DeviceState Rect(308, 80, 276, 176), центр 446,168) → SystemInfo; НАСТРОЙКИ
(SystemFunctions Rect(308, 667, 276, 117), центр 446,725) → Settings.
Трети-координаты выше (500/300/100, y=424) верны для Reader с открытой книгой.

Зоны остатка этапа 2 (трети площади страницы y 80..784, x 16..584):
- верх: y 80-314; центр: y 314-549; низ: y 549-784.
Остаток = старые тёмные штрихи на новом светлом фоне: вычесть локальный фон,
нормировать на контраст ч/б, сверить с контролем B→B (верх/центр/низ отдельно).
Нижний margin Reader (784-800) ВНЕ панели Page — дефект тёмного низа на остаток страницы
не влияет, но влияет на низ Home (667-800, чеклист этапа 1).
