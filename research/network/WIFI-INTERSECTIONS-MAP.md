# Карта пересечений Wi‑Fi с EBC, подсветкой и возвратом в loader

Дата: 19.12.2026 (офлайн, статический анализ). Источники: ядро RKFW `research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img` (KOFF 425536, строки извлечены этого же дня), `research/unknown-aspects/WIFI-CHIP-IDENTITY-DEEP.md`, `research/unknown-aspects-wave2/PIN-MUX.md`, `research/hardware/RK29-PIN-FUNCTIONS.md`, `research/unknown-aspects/FRONTLIGHT-DEEP.md`, код платы `crates/platform-rk29/src/{bringup,frontlight,board,loader_reboot}.rs`, `firmware/kernel/src/panel_control.rs`.
Нумерация GPIO: `port*32 + bank*8 + pin` (A=0,B=8,C=16,D=24). Проверено на известных: PIN5_PD2=186, PIN6_PB2=202, VCOM=209, power-key=199.

## 0. Идентичность и интерфейс Wi‑Fi (вход в карту)

| Факт | Значение | Источник | Статус |
|---|---|---|---|
| Чип | Realtek RTL8188EUS, USB 2.0, 2.4 ГГц 1×1, кристалл 24 MHz на модуле | фото разборки + строки `rtl8188e_iol_efuse_patch`, `UpdateHalRAMask8188EUsb`, `Realtek 8188EU USB WiFi driver` | PROVEN (TB-176FL) |
| Интерфейс | **USB за host-контроллером**, не SDIO: `thost20` (×4), `host20_hcd`, `hclk_usb_peri`; SDIO-хост `rk29_sdmmc` в образе есть, но SDIO ID для Wi‑Fi не компилирован | строки ядра; WIFI-CHIP-IDENTITY-DEEP §3.2 | PROVEN (интерфейс), UNKNOWN (VID:PID — только runtime) |
| Контроллер OTG | `usb20_otg`, `dwc_otg_pcd`, `dwc_otg.*`-параметры — отдельный DWC OTG (внешний разъём/device-режим) | строки ядра | PROVEN (наличие), предположение: внешний разъём и loader-режим на нём |
| Power-вейлы Wi‑Fi | `GPIO_WIFI_POWER` = GPIO 202 (PIN6_PB2); `phy_power_en` = GPIO 200 (PIN6_PB0); rfkill `rk29sdk_rfkill`/`poweronpin` делит refcount с фантомным BT | строки ядра + board-config; WIFI-CHIP-IDENTITY-DEEP §3.1 | PROVEN (запрос GPIO board-init), UNKNOWN (схема рейла на плате) |
| Suspend Wi‑Fi | `8188eu.rtw_enusbss` (USB-suspend для энергосбережения), `usb_serial_suspend`; `rockchip_wifi_shutdown` при выключении | строки ядра | PROVEN (наличие кода), порядок с panel/backlight suspend — предположение |

## 1. Wi‑Fi ↔ EBC (панель)

| Ресурс | Пересечение | Источник | Статус |
|---|---|---|---|
| Шина | **Нет.** Wi‑Fi = USB host (`thost20`); EBC = параллельный SMC bank 0 + регистровый блок 0x10114000, 22 вывода GPIO0-группы | RK29-PIN-FUNCTIONS §EBC; строки `thost20`; bringup.rs EBC_PIN_MUX | PROVEN (разные шины) |
| Питание | Прямых общих вейлов нет: панель = TPS65185 (GPIO 217/186/209), Wi‑Fi = GPIO 202/200. Общая батарея/PMIC-домен — на уровне платы | POWER-TREE.md не упоминает wifi/usb (пробел); board.rs TPS65185 | предположение платы (домен), UNKNOWN (схема) |
| GPIO/mux | Косвенное: обе линии сидят в GPIO-доменах, но Wi‑Fi control-пины на **port 6**, у которого нет iomux-регистров (фиксированный GPIO); EBC-пины на GPIO0/port5 с mux-полями. Port-6 регистры (DDR/DR) пишет и наш teardown (бит 17 = VCOM 209), но не биты 202/200 | PIN-MUX §1 (port 6 — none); panel_control.rs REGISTERS | PROVEN (структурно: разные пэды, общий port-6 блок регистров) |
| IRQ | **Нет у Wi‑Fi** (USB-устройство: прерывание внутри host-контроллера); у EBC есть `hostint`. Пересечения нет | строки ядра; RK29-PIN-FUNCTIONS (hostint) | PROVEN (отсутствие) |
| Такты | Разные гейты CRU: EBC = CLKGATE3 (биты 0,1,2,6,7,8,9,21); Wi‑Fi host = `hclk_usb_peri` (имя PROVEN, offset гейта UNKNOWN); модуль тактируется своим 24 MHz | строки ядра; bringup.rs EBOOK_CLOCK_GATE_BITS | PROVEN (разные имена), UNKNOWN (offset hclk_usb_peri) |

## 2. Wi‑Fi ↔ подсветка (frontlight)

| Ресурс | Пересечение | Источник | Статус |
|---|---|---|---|
| Шина | **Нет.** Подсветка = PWM0 на паде GPIO1B5 (GPIO 45), гейт CLKGATE2 бит 21; Wi‑Fi = USB host | frontlight.rs; строки `thost20` | PROVEN |
| Питание | Общего PROVEN-вейла нет: LED-рейл подсветки не декодирован (H1 из optics-разбора: кандидат GPIO186 или внешний драйвер); Wi‑Fi = 202/200. Возможная общая LED-цепь платы — UNKNOWN | optics-timeline.md; FRONTLIGHT-DEEP §6–7 | UNKNOWN (схема LED-рейла) |
| GPIO/mux | Нет общих пэдов: PWM-пад GPIO1B5 (mux GRF+0x50 биты 27:26); Wi‑Fi-пины port 6 + выделенные USB-пады. Port-4 mux-поля (GPIO4A5/A6 = 137/138, otg drvvbus) не пересекаются с PWM-падом | frontlight.rs PWM_MUX_SHIFT; строки `gpio4a5_otg0drvvbus_name` | PROVEN (разные пэды) |
| IRQ | Нет ни у подсветки, ни у Wi‑Fi | FRONTLIGHT-DEEP; строки | PROVEN |
| Такты | PWM = CLKGATE2 бит 21; Wi‑Fi = hclk_usb_peri. Разные | frontlight.rs; строки | PROVEN |
| Suspend-координация | Factory координирует suspend подсветки (`rk29_backlight_pwm_suspend/resume`, `rk29_bl_suspend/resume`, трогает GPIO 186/45) и USB/Wi‑Fi suspend (`rtw_enusbss`, `usb_detect_do_wakeup`) в одном early-suspend потоке; порядок и взаимные блокировки — не восстановлены | строки ядра; FRONTLIGHT-DEEP §6.2 | предположение (наличие общего suspend-потока), UNKNOWN (порядок) |

## 3. Wi‑Fi ↔ возврат в loader (RockUSB / download mode)

| Ресурс | Пересечение | Источник | Статус |
|---|---|---|---|
| Шина/порт | Косвенное: loader-режим presents USB **device** на OTG-порту (`usb20_otg`/`dwc_otg_pcd`, VBUS drive GPIO 137/138 = GPIO4A5/A6, `otg0_drv_vbus`/`otg1_drv_vbus`, `DWC_OTG: DVBUSID/DVBUSPULSE`); Wi‑Fi сидит на host-контроллере `thost20`. Пересечения на одном контроллере нет, но и OTG, и host делят один USB-phy-домен питания платы | строки ядра; loader_reboot.rs (power-key 199) | PROVEN (разные контроллеры), предположение (общий USB-phy-домен питания) |
| Питание | При reboot factory гасит Wi‑Fi через `rockchip_wifi_shutdown`/rfkill; наш bare-metal kernel Wi‑Fi-драйвера не имеет, рейл 202/200 не трогает — в наших запускаях Wi‑Fi заведомо обесточен после board-init factory или не включался вовсе | строки ядра; отсутствие wifi-кода в firmware/kernel | PROVEN (наш kernel не включает рейл), UNKNOWN (состояние рейла в loader) |
| GPIO/mux | Power-key возврата = GPIO 199 (port 6, bank C pin 7); Wi‑Fi control = 202/200 (port 6, bank B). Один port-6 блок DDR/DR, разные биты (17? нет: 199=бит 7 port6, 202/200 = биты 10/8 port6). Наш teardown пишет Gpio6 DDR/DR бит 17 (209) — не трогает 199/202/200 | строки ядра; panel_control.rs REGISTERS; E-247 | PROVEN (разные биты port-6) |
| IRQ/wake | Домен wake общий: `WAKEUP_GPIO`, `wakeup gpio0..6`, `usb_detect_do_wakeup`, `sd det_gpio changed, send wakeup key!`, `DWC_OTG: core_if->usb_wakeup`. USB-событие (вставка/извлечение) может будить и слать wake-key; возврат в loader в нашем kernel — командный (`reboot loader`), не wake--driven. Какой GPIO стоит на USB-wake против power-key 199 — не восстановлено | строки ядра; loader_reboot.rs | PROVEN (общий wake-домен), UNKNOWN (карта wake-GPIO) |
| Такты | Loader-режим = ROM download mode, такты Wi‑Fi irrelevant; hclk_usb_peri в download mode не используется (предположение ROM) | строки; loader_reboot.rs | предположение |

## 4. Пробелы и различающие измерения (когда стенд доступен)

1. **Offset гейта `hclk_usb_peri`** в CRU и его бит — один readback CRU-гейт-регистров при включённом Wi‑Fi vs выключенном.
2. **Схема LED-рейла подсветки** (общий ли с Wi‑Fi/USB-доменом) — замеры напряжений на индукторах/вейлах модулей (на фото модуля виден только модульный SL-душок, платная обвязка не трассирована).
3. **Порядок early-suspend** backlight vs USB/Wi‑Fi в factory — дамп порядка вызовов из suspend-потока (строки есть, порядок нет).
4. **Карта wake-GPIO** (какой из `wakeup gpio0..6` бит на USB detect против power-key 199) — чтение wakeup-регистров при имитации вставки USB.
5. **VID:PID Wi‑Fi** runtime (0BDA:8179 — внешний справочник, в образе нет) — lsusb при живом Wi‑Fi.

## 5. Что доказано для TB-176FL отдельно от предположений драйвера

**PROVEN (image/плата/код):** интерфейс USB (не SDIO); чип RTL8188EUS; power-GPIO 202/200 и rfkill-шейринг; отсутствие SDIO-ID Wi‑Fi; разные шины EBC(SMC)/PWM(USB host)/OTG(DWC); port-6 без iomux-регистров; отсутствие GPIO-IRQ у Wi‑Fi и подсветки; power-key 199; наш kernel не включает Wi‑Fi-рейл и не трогает биты 202/200/137/138.
**Предположения драйвера/плат:** общий USB-phy-домен питания OTG+host; общий suspend-поток порядок; состояние Wi‑Fi-рейла в loader; домен батареи/PMIC между панелью и Wi‑Fi; ROM-игнор hclk_usb_peri в download mode.
**UNKNOWN:** offset hclk_usb_peri; схема LED-рейла; карта wake-GPIO; VID:PID; порядок suspend-координации.

## Ночное уточнение (explore, 20:40) — init-последовательность, wake-таблица, гэпы перед физическим тестом

**Wi‑Fi init (RTL8188EUS по USB-host) — все 7 шагов в нашем bare-metal kernel GAP.**
Колонка Factory = наличие компонентов в factory-образе (строки ядра); порядок borтовой
исполняемости на плате строками НЕ доказан.

| # | Шаг | Kernel | Factory |
|---|---|:---:|:---:|
| 1 | GPIO power rails 202/200 (port 6) | GAP | YES |
| 2 | VBUS OTG bring-up 137/138 (GPIO4A5/A6) | GAP | YES |
| 3 | USB host clock enable (hclk_usb_peri) | GAP | YES |
| 4 | USB controller init (thost20 / host20_hcd) | GAP | YES |
| 5 | USB enumeration (RTL8188EUS identity) | GAP | YES |
| 6 | Firmware download (rtl8188e_iol_efuse_patch) | GAP | YES |
| 7 | Interface binding (rtw_enusbss) | GAP | YES |

Проверено локально: в *.rs kernel нет ссылок `thost20`/`host20_hcd`/`dwc2`/`usb_host`/`hcd`/`wlan0`/`rtw_`;
единственное упоминание чипа — метаданные desktop-companion
(`apps/desktop-companion/src-tauri/src/lib.rs:1543`). Наш kernel не имеет USB-host stacks и Wi‑Fi драйвера —
он не переключает 202/200 в board-init.

**Wake-source таблица** (cross-check SUSPEND-WAKE-MODEL T1–T6 / FS1–FS7; хотя бы частично закрывает
UNKNOWN «карта wake-GPIO»):

| Источник | Роль | S-state | UART alive? |
|---|---|:---:|:---:|
| GPIO 199 | Power Key (active-low, E-247) | S0–S3 | Unknown (F5) |
| USB | VBUS detect/wakeup | S1–S2 | Unknown (F5) |
| SD | SD card detect | S1–S2 | Unknown (F5) |
| RTC | Alarm wake (alarm_set_rtc, HYM8563) | S1–S2 | Unknown (F5) |
| GPIO 45 | PWM pad (output 0 in S2) | S2 | Unknown (F5) |

Альтернативное объяснение: UART-консоль может гейтиться PM независимо от состояния CPU (S2) — тогда
`no_console_suspend` бесполезен, если физический pin/clock-домен отключён. Опровержение: физический UART-capture
во время factory `early_suspend` — если баннер `early_suspend: sync` появился, но ввод потерян, UART-alive
sleep опровергнут.

**Clocks/IRQ (по смыслу; точные строки — regs.rs/bringup.rs):** Wi‑Fi host = `hclk_usb_peri` (offset CRU неизвестен),
отдельно от дисплейных `hclk_ebook`/`dclk_ebook` (CLKGATE3, bringup.rs); EBC IRQ 47 (`EBC_IRQ`, regs.rs:29,
проверено); touch и Wi‑Fi не делят EBC/дисплейный IRQ (Wi‑Fi использует interrupts host-контроллера,
отдельного GPIO-IRQ нет).

**Конкретные гэпы перед безопасным физическим Wi‑Fi/sleep-тестом:**
1. USB-host stack (dwc2 или эквивалент) для enumeration;
2. Безопасная последовательность GPIO 202 (power) / 200 (phy) против latch-up при boot;
3. `early_suspend`/`late_resume` handlers в нашем kernel + регистрация wake-источников;
4. Доказательство, что alarm HYM8563 RTC физически достигает wake-логики SoC на плате;
5. Измерение clock-домена UART во время S2 (восстановление без hard reset).

Оставшиеся UNKNOWN: VID:PID RTL8188EUS на этой плате; bit offset hclk_usb_peri в CRU.
Линия touch-IRQ закрыта (проверено в коде, не по cite explore): `TOUCH_IRQ = 102` = touch-GPIO 2
+ смещение 100 (`crates/platform-rk29/src/board.rs:268-275`, юнит-тест board.rs:455-457) — это нумерация
Linux-карты платформы, физическая доставка на борту не проверена; touch не делит ни EBC
(`EBC_IRQ = 47`, regs.rs:27-29), ни дисплейный IRQ — у Wi‑Fi GPIO-IRQ вообще нет.
