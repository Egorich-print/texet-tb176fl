# Ввод: кнопки, touch, RTC и Android input — OEM v1.0

**Объект:** research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img  
**Метод:** офлайн-сопоставление извлечённого Linux 2.6.32.27 ARM Image, его статического разбора и сохранённых live-логов/getevent. Целевой образ не запускался; устройств, сети и сборок не использовал. Offsets ниже — от начала извлечённого kernel Image (K), если явно не указан VA/физический адрес.  
**SHA-256 IMG:** 1804e8b441945b903fc1889c8f8076f98cf1f247647746cf773b7976b884665c

## Короткий вывод

OEM связывает CYTOPS-touch по I²C с Linux input: отдельный GPIO IRQ будит ISR, отложенная работа читает отчёт, масштабирует 11-битные координаты в landscape 800×600 и выдаёт multitouch-события. Отдельный keypad/gpio-keys даёт системные кнопки, включая Power и Back. RTC HYM8563 регистрируется через I²C и Linux RTC core, но не является Android input event. Сохранённые live-данные подтверждают input event0/event1 и оси, но не содержат полной трассы нажатий и не устанавливают точные Android keylayout mappings.

## 1. Аппаратные шины и идентичность

| Путь | Подтверждённое подключение | Свидетельство |
|---|---|---|
| Touch | cytts_touch, I²C 7-bit 0x71; фактический Linux adapter i2c-2 (2-0071). Статическая таблица называет bus 1, но это номер регистрации, не Linux i2c-N. | Kernel record K:0x1EB78, регистрация из machine_rk29_board_init K:0x62A8; live sysfs/kernel log 2-0071. E-169/E-170/E-184. |
| RTC | rtc_hym8563, I²C 0x51; фактический i2c-0 (0-0051). Статическая таблица bus 1 — registration order. | Kernel record K:0x1EB00 и live sysfs/log; LIVE-CONSOLE-FACTS §4, E-169/E-178/E-184. |
| Кнопки | rk29-keypad, gpio-keys; отдельное input device, не touch и не I²C. | Live /dev/input/event0; OEM key-button records K:0x4E5CA0, platform data K:0x4E5C90, E-185/E-247. |
| Touch input | /dev/input/event1, имя cytts_touch; /devices/platform/rk29_i2c.2/i2c-2/2-0071/input/input1. | Live getevent -p, LIVE-CONSOLE-FACTS §5.1 / E-185. |

I²C adapter bases в live kernel: i2c-0 0x2002C000, i2c-1 0x20054000, i2c-2 0x20058000, i2c-3 0x2005C000 (E-181). Base не доказывает конкретную проводку клиента.

Семейство touch-драйвера: Cypress/Infineon InTouch/CYTOPS (cytts_touch, inferpoint_*). Точный номер микросхемы прошивка не хранит и probe не считывает: **неизвестен**. Это вывод о семействе драйвера и live binding, не чтение маркировки COG. Touch-драйвер один в образе.

## 2. Touch: IRQ → I²C → Linux input

### 2.1 Настройка/прерывание

- Драйвер жёстко задаёт reset GPIO 205 (K:0x27EB98), IRQ GPIO 2 (K:0x27EBBC) и Linux IRQ 102 (K:0x27ED78/0x27ED80). Platform data пусты. Для этой пары разность равна 100, универсальная формула не доказана; это не устанавливает электрическую полярность или edge/level trigger.
- Probe настраивает IRQ pin input с pull-up и reset output (начальный уровень 1), выполняет msleep(100) и msleep(500) вокруг reset, регистрирует input device, затем request_threaded_irq(102, inferpoint_ts_isr, NULL, …); ISR вызывает schedule_delayed_work с задержкой 0 ([TI1–TI2](touch-irq.md)). Точная последовательность уровней reset и полярность сброса частично не установлены; эти задержки не являются измерением требований микросхемы.
- ISR не читает I²C: выставляет flag, отключает IRQ без ожидания и ставит delayed work с delay 0. Work читает и выдаёт кадр. Timer polling не найден. Повторное включение IRQ и edge/level trigger оставлены неизвестными в сохранённом разборе.
- Resume пульсирует reset GPIO 205 без I²C. Early suspend отправляет standby-команду.

### 2.2 Протокол и поля отчёта

Touch I²C client 0x71: один вызов i2c_transfer с двумя сообщениями (запись 0x00, чтение 13 байт). K:0x27F134 — опрос, K:0x27F01C — отдельная запись в earlysuspend. См. [проверку E-177](touch-transfer.md).

| Offset в 13-байтном report | Обработка OEM driver |
|---|---|
| 0–1 | игнорируются |
| 2 | status/count; биты 0–3 описаны как число пальцев, bit 1 сигнализирует второй палец |
| 3–4 | Y0, little-endian |
| 5–6 | X0, little-endian |
| 7–8 | игнорируются |
| 9–10 | Y1, little-endian |
| 11–12 | X1, little-endian |

X_raw = b[5] + 256*b[6], Y_raw = b[3] + 256*b[4] (для второго пальца аналогично):

- X_input = (800 * X_raw) >> 11
- Y_input = (600 * Y_raw) >> 11

Это целочисленная операция сдвига, не float и не измеренная калибровка. Размеры жёстко заданы в драйвере (K:0x27EB4C…0x27EE6C); координаты 11-битные по использованной арифметике. Драйвер не преобразует их в portrait panel coordinates.

### 2.3 Linux input-события / Android

Входное устройство регистрируется как Linux input device, затем доступно Android input stack как /dev/input/event1. OEM выдаёт:

- EV_ABS ABS_MT_POSITION_X (0x35) и ABS_MT_POSITION_Y (0x36) для пальцев;
- EV_KEY BTN_TOUCH (0x14A) при касании/отпускании; второй-палецный EV_KEY code 0x102;
- EV_SYN SYN_MT_REPORT (2) после пальца и EV_SYN SYN_REPORT (0) в конце кадра.

Live getevent -p limits (LIVE-CONSOLE-FACTS §5.1, E-185): TOUCH_MAJOR 0x30 max 255, TOUCH_MINOR 0x32 max 15, POSITION_X 0x35 max 800, POSITION_Y 0x36 max 600, TRACKING_ID 0x39 max 2. ABS_MT_SLOT отсутствует: slot-less protocol A. Capability list не доказывает, что каждый код выдаётся в каждом frame.

Factory release path имеет аномалию: выдаёт ABS_PRESSURE=0, BTN_TOUCH=0, затем ещё key event вместо ожидаемого чистого завершающего SYN_REPORT. Это описание OEM кода, не доказательство корректной обработки release Android во всех случаях.

Android InputReader обычно преобразует evdev touch в Android motion/touch stream, но конкретные *.kl/*.idc, выбранная Android rotation policy и downstream app callbacks здесь не прослежены. Поэтому точные Android KeyEvent/MotionEvent поля и преобразование до приложения **не подтверждены**. Android 2.3.1/API 9 и reader APK известны из образа, но не устанавливают keylayout автоматически.

### 2.4 Ориентация — два разных преобразования

Панель portrait 600×800, touch input space landscape 800×600. Нужен четверть-оборот между пространствами, но firmware-драйвер отдаёт landscape координаты как есть. Обе кандидатные карты допустимы:

- clockwise: (panel_x, panel_y) = (Y_input, 799 - X_input);
- counterclockwise: (panel_x, panel_y) = (599 - Y_input, X_input).

Направление из прошивки не определяется: для выбора требуется известная точка касания на физическом углу. Не путать системную surface/framebuffer rotation с touch→panel rotation; это разные слои.

## 3. Кнопки и GPIO

OEM key table содержит два 32-byte rk29_keys_button record: code, code_long_press, gpio, adc_value, adc_state, active_low, desc, wakeup.

| Клавиша | Linux code | Long-press code | GPIO | active-low | wakeup |
|---|---:|---:|---:|---|---|
| Power | 116 (KEY_POWER) | 0 | 199 (GPIO6_A7) | да | да |
| Back | 158 (KEY_BACK) | 102 (KEY_HOME) | 70 | да | — |

Таблица K:0x4E5CA0, platform data K:0x4E5C90 (buttons=0xC08EDCA0, nbuttons=2, chn=-1, rep=0); E-247. Для Power GPIO port mapping даёт GPIO bank physical base 0x2003E000, input level register EXT_PORT 0x2003E050, bit 7/mask 0x80; нажатие active-low — соответствующий бит cleared. GPIO/pull state физически в этой сессии не измерялся; E-247 оставляет mux/pull неизвестными.

Live inventory говорит о /dev/input/event0 rk29-keypad/gpio-keys и capabilities 0x66, 0x74, 0x8F, 0x9E, 0xC3, 0xC4 (E-185). Это capability list, не наблюдённые нажатия. Нельзя автоматически отождествлять все шесть кодов с двумя GPIO records: состав keypad/input registration шире, точная таблица соответствия физическим кнопкам и Android keylayout не предоставлена. Доказаны отдельно static Power/Back GPIO records и live агрегированное event0.

Ожидаемый Android путь: gpio-keys → evdev event0 → Android input reader → key event; конкретная mapping/фильтрация неизвестна. Back long-press code 102 (KEY_HOME) — факт таблицы ядра, но точное Android поведение (long press, HOME action, dispatch) без keylayout/логов приложения не подтверждено.

## 4. RTC и прочие датчики

RTC-клиент rtc_hym8563 по адресу 0x51 зарегистрирован статически; live node — i2c-0 0-0051. Boot log сообщает регистрацию как rtc0, выбор для alarms и установку system clock с RTC (LIVE-CONSOLE-FACTS, E-178/E-184). Это I²C → rtc-hym8563 → Linux RTC core → system clock/alarm, не /dev/input/event* и не сенсорный EV_*. Историческое время из лога не считать актуальным. Точность, backup cell и качество oscillator не измерялись.

В доступных источниках не найдено доказательства отдельного акселерометра/гироскопа или Android sensor event source. Батарейные напряжение/процент идут от SoC ADC и battery driver в power-supply API, не от input sensor. Отсутствие найденного драйвера в этом ограниченном просмотре не доказывает отсутствие любого физического датчика.

## 5. SHA, адресная база и расхождения

| Артефакт | Размер/идентификатор | SHA-256 |
|---|---:|---|
| OEM update IMG | 162,494,052 B; RKFW update container | 1804e8b441945b903fc1889c8f8076f98cf1f247647746cf773b7976b884665c |
| Извлечённый boot/recovery kernel | 5,339,176 B; raw ARM Image; K base 0xC0408000 | 8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c |

Kernel VA = K offset + 0xC0408000 (соответствие проверено по banner/symbol и зафиксировано в research/kernel/BOARD-CONFIG.md). VA — виртуальный адрес загруженного ядра, не file offset IMG и не физический адрес. IMG→kernel payload учитывает Android boot container: IMG offset 0x67E40 для boot, 0x627E40 для recovery (BOOT-IMAGES.md §§1–2).

**Уточнение 20.12.2026:** E-177 подтверждён по числу сообщений в ARM-коде. Ожидается repeated START; фактическая осциллограмма не снималась. Прежняя трактовка двух вызовов для опроса отозвана.

## 6. Открытые факты / пределы

1. Точный CYTOPS silicon part number, report rate и электрическая полярность/trigger IRQ не установлены.
2. Направление quarter-turn touch→panel не установлено. Android surface rotation не подменяет это знание.
3. Не просмотрены точные Android keylayout/device-id config файлы; ни KEY_HOME dispatch, ни все шесть event0 capabilities не сопоставлены физическим кнопкам/приложению.
4. Live input evidence — inventory и axis capabilities; реальная последовательность касаний/нажатий не захвачена для этой работы.
5. RTC accuracy/backup power неизвестны; не найденный датчик не объявляется отсутствующим.
6. Статический анализ и live данные относятся к сохранённому OEM kernel SHA выше. Они не гарантируют одинаковость на неизвестной аппаратной/прошивочной ревизии.

## Источники

- research/hardware/TOUCH-PROTOCOL.md §§1–6 — I²C report, парсинг, масштабирование, события, GPIO/IRQ.
- research/unknown-aspects-wave2/TOUCH-IRQ-BOOT.md §§1–8 — probe/IRQ/reset/standby и неизвестные.
- research/kernel/BOARD-CONFIG.md §§2–3, 6 — I²C records и GPIO touch.
- research/device/LIVE-CONSOLE-FACTS.md §§4–5 — live adapter/input inventory.
- research/EVIDENCE-INDEX.md E-169, E-170, E-177, E-178, E-184, E-185, E-247 — указатели и коррекции.
- research/factory-firmware/extracted/BOOT-IMAGES.md §§1–2 — kernel identity, offsets, SHA.
- reports/oem-full-20261220/inventory.md — сверка статических и live фактов/ограничений.
