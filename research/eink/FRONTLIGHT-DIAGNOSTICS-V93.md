# v93 frontlight diagnostics — owners, sequence test, expected signatures

Дата: 19.12.2026 (ночная офлайн-смена). Источник фактов: OEM `research/unknown-aspects/FRONTLIGHT-DEEP.md` §4/§6/§6.1/§6.2/§7; Rust `crates/platform-rk29/src/{bringup,frontlight,board}.rs`, `firmware/kernel/src/{panel_control,vcom_hw}.rs`; оптика №95 `scratch/panel/2026-12-19/v92/run-95/optics-timeline.md`.

**Принцип диагностики v93:** сначала **без изменения уровней линий** — только чтение DDR/DR/mux/gate/PWM-регистров в опорных точках + тест последовательности записи. Readback регистра показывает *программный* уровень, **не напряжение на пине** — каждый electrical-вывод коррелируется с оптическим YAVG (видео) и состоянием EBC-кадра, а не с одним чтением.

---
## 1. Инвентаризация владельцев линий (OEM ↔ Rust)

| Линия | GPIO / pad | OEM-владелец и порядок | Rust-владелец и порядок | Mux / направление |
|---|---|---|---|---|
| **186** = panel power **и** backlight ctr | port5 pin26 (5·32+26), `RK29_PIN5_PD2` | backlight io_init: `direction_output(186,0)`, `set(186,0)`; через **msleep(50)** после PWM `set(186,**1**)` (§4 шаг 9, §6 шаг 5). E-Ink: high=power-**down**, low=power-**up** (§6.1, active-low) | `bring_up_ops` шаг 3: `DriveGpio(186, LOW=power_on)`; `boot_state_ops` шаг 1: LOW; `tear_down_ops` шаг 1: **HIGH** (power off). `panel_control` REGISTERS: Gpio5 DDR bit26 + DR bit26. **frontlight enable_ops НЕ трогает 186** (frontlight.rs:87–89) | DDR=Gpio5 0x04 bit26; DR=Gpio5 0x00 bit26. Ordinary I/O (не mux-функция) |
| **45** = PWM0 pad | port1 pin13 = `GPIO1B5` | `rk29_mux_api_set("gpio1b5_pwm0_name",1)` (§4 шаг 4); в **suspend** request output value 0 (§6.2 шаг 4), free в resume | `frontlight::PWM_PIN=(1,13)`; mux в `GRF_GPIO1L_CON` (GRF+0x50) биты **27:26**, функция **1**=PWM0. Ядро **не трогает 45 как GPIO** — только как PWM-пад через mux | GRF+0x50 bits 27:26 = 0b01 (PWM0) |
| **152** = CABC enable | port4 pin24 (4·32+24), `FB_LCD_CABC_EN_PIN` | `rk29_fb_io_init`: low при boot; high когда EBC powered (`ebc_power_on`) | `bring_up_ops` шаг 4: `DriveGpio(152, HIGH=power_on)`; `boot_state_ops` шаг 2: LOW; `tear_down`: LOW. panel_control REGISTERS: Gpio4 DDR/DR bit24 | DDR=Gpio4 0x04 bit24; DR=Gpio4 0x00 bit24 |
| **209** = VCOM ctr / "backlight ctr" | port6 pin17 (6·32+17) | VCOM-путь; backlight-драйвер тоже печатает `RK29_PIN5_PD2` в suspend | `bring_up_ops` шаг 5: `DriveGpio(209, HIGH=power_on)`; `tear_down`: LOW. panel_control REGISTERS: Gpio6 DDR/DR bit17. `vcom_hw` владеет рейлом (I²C TPS65185) | DDR=Gpio6 0x04 bit17; DR=Gpio6 0x00 bit17 |
| **EBC bus mux** | GRF[0xC0] bits 23,22 | `ebc_io_init`: `GRF[0xC0] \|= 0x00C00000` power-up; `&= ~` power-down (file 0x400A4/0x401F0) | `bring_up_ops` шаг 2: SetBits GRF[0xC0] |= 0x00C00000; `boot_state_ops` шаг 3: то же; `tear_down`: снимает | GRF 0xC0 mask 0x00C00000 |
| **PWM clock gate** | CLKGATE2 (CRU+0x64) bit21, active-low | clk object id 85 → 0x64, bit 21; live factory `0x07CC300E` bit21 clear при горющем свете | `frontlight::enable_ops` шаг 1: ClearBits CLKGATE2 bit21 (открыть) | CRU 0x64 bit21 |
| **EBC clocks** | CLKGATE3 (CRU+0x68) | EBC probe открывает в 0x19BFE0 | `bring_up_ops` шаг 1: ClearBits CLKGATE3 `EBOOK_CLOCK_GATE_BITS=0x002003C7` (биты 0,1,2,6,7,8,9,21); **бит 21 не защёлкивается** (CLKGATE3-BIT21.md) | CRU 0x68 |

**PWM-регистры (обе стороны совпали по №95 readback):** base 0xFED50000 / phys 0x20050000; +0x00 ctl, +0x04 duty, +0x08 period, +0x0C mask. №95: ctl=0xC9, duty=0x23D8 (9176), period=0x4650 (18000), mask=9, gate CLKGATE2=0.

---
## 2. Расхождения Rust ↔ OEM (кандидаты в причину 30.5 с)

| # | Расхождение | OEM | Rust №95 | Влияние? |
|---|---|---|---|---|
| D1 | **GPIO186 уровень после PWM** | `set(186,1)` через msleep(50) — **HIGH** | enable_ops **не трогает 186**; panel-путь держит **LOW** (power on) | **Главный кандидат.** Если 186=HIGH — это LED-enable (active-high §6), наша лампа не включалась нами; №95 свечение в 102.75 при 186=LOW значит, что LED-рейл включён чем-то другим |
| D2 | **порядок clk_enable** | clk_enable **после** записи PWM-регистров (§4 шаг 7 после 6) | gate открывается **первым** (enable_ops шаг 1) | Слабое. Наш порядок — канонически безопасный (писать в разблокированный блок). Не даёт 30 с темноты |
| D3 | **инверсия duty** | `update_status` инвертирует level=0xFF−brightness (§4) | duty_count **без инверсии** (9176 для 130) | Neutral. Live-факта factory №95 showed 9176 (не 8824) → либо direct-flag, либо инверсия не применена на этой плате. Не причина задержки |
| D4 | **GPIO45 как GPIO** | suspend request output 0 (§6.2) | ядро не трогает 45 как GPIO | Unknown (§7.4). Роль не декодирована |

---
## 3. Сопоставление с №95 — наблюдение vs гипотезы

**Наблюдаемое (факт, без интерпретации):**
- PWM-регистры защёлканы к 72.241 (readback верен, все 5 полей + gate=0).
- Пол YAVG=18.0 plat весь период 0–102.66 с, включая обе PHOTO-паузы → lamps DARK 30.5 с после команды.
- Ступень 18→172→234 между кадрами 102.720/102.780 (видео PTS ≈102.75); клип+спад до 149 за ~1.2 с = автоэкспозиция камеры.
- Включение ~102.75 не совпадает ни с одним UART-событием (last PHOTO home 93.287; frame done 103.284 — на 0.53 с ПОСЛЕ).
- Наш 186 был LOW всё время (panel power on); 45/209 не дёргались frontlight-путём.

**Гипотезы (конкурирующие, требуют различающего readback+оптики):**
- **H1 — LED-enable = GPIO186 HIGH.** Lamp включилась не Our PWM, а когда EBC/panel-последовательность в конце кадра (102.75) транзитом подняла 186 или связанный рейл. *Проверка:* читать DR Gpio5 bit26 + оптический YAVG в точке 102.75; если YAVG-ступень совпадает с переходом 186 LOW→HIGH — H1 подтверждена.
- **H2 — полярность duty/active-low LED.** При duty 51% и active-low драйвере лампа горит ~49%; но это не даёт 30 с темноты, значит H2 сам по себе недостаточен. *Проверка:* записать инвертированный duty 8824, сравнить YAVG-устойчивый уровень (149 vs другое) — settles active-high/low.
- **H3 — EBC-mux / VCOM-рейл coupling (§7.1).** Лампа сидит на рейле, который поднимается только когда EBC-кадр дошёл до конца (frame done 103.284); ступень 102.75 — предвестник. *Проверка:* читать GRF[0xC0] bits 23,22 + DR Gpio6 bit17 (209) до/после кадра в паузе; если change в 102.75 коррелирует с YAVG — H3.
- **H4 — 30.5 с = clock-gate не энерджил PWM сразу.** Отвергается: gate CLKGATE2 readback=0 (открыт) с 72.241, и duty/period защёлканы. Но проверить: читать CLKGATE2 bit21 + PWM +0x00 ctl в точке 102.75 — если ctl/gate изменились там, H4 revived.

---
## 4. v93 diagnostic — read-only последовательность (без смены уровней)

Точки замера (все — **чтение**, ни одной записи уровня 186/45/209):
- **T0** сразу после `frontlight enable_ops` (≈72.241): readback PWM +0x00/+0x04/+0x08/+0x0C, CLKGATE2 (0x64), GRF+0x50 bits 27:26, DDR/DR Gpio5 bit26 (186), Gpio6 bit17 (209), GRF[0xC0].
- **T1** в середине первой PHOTO-паузы (≈84 с): те же + опический YAVG-якорь (должен быть 18.0, dark).
- **T2** в точке свечения (≈102.75, ловить по frame-tick или по IRQ EBC): те же + YAVG. **Ключевая точка** — здесь ищем, что изменилось между T1 (dark) и горящим состоянием.
- **T3** после frame done (≈103.3): те же + YAVG (устойчивый 149).
- **T4** teardown: confirm tear_down_ops порядок (186 HIGH → mux off → 152/209 LOW → clocks) и readback CLKGATE3 бит 21 (§4 CLKGATE3-BIT21.md).

**Тест последовательности (без железа, host-test) — УЖЕ СУЩЕСТВУЕТ:** `frontlight.rs:372 the_enable_sequence_is_the_factory_s_and_nothing_else` пинит ровно 8 ops в порядке factory-§4 (gate → mux clear → mux set → 0x0C=0x80 → 0x0C=0x09 → 0x08=period → 0x04=duty → 0x00=0x00) **и** строки 441–448 паникуют при любом `Op::DriveGpio` в секвенции — то есть гарантируют, что frontlight не пишет уровни 186/209/45. Тест входит в 180 platform-rk29 (PASSED на gate). For v93: усилить guard явным assert-ом на отсутствие `Op::Write32`/`ClearBits`/`SetBits` с `Block::Gpio5`/`Block::Gpio6` (сейчас таких ops в секвенции нет вообще, но явный блок-гард ловит регресс надёжнее, чем полагаться на отсутствие DriveGpio).

---
## 5. Таблица ожидаемых признаков (signature) для каждой гипотезы

| Гипотеза | Ожидаемый sign в T2 (точка свечения 102.75) | Опровергающий sign | Различающий доп. шаг |
|---|---|---|---|
| **H1** 186=LED-enable | DR Gpio5 bit26 transitioning LOW→HIGH в T2; YAVG-ступень совпадает по кадру | 186 остаётся LOW в T2, но YAVG растёт → 186 не при чём | Талькать 186 HIGH вручную (UART-зонд) сразу после PWM; если lamp загорится за ~50 мс — H1 |
| **H2** duty polarity | YAVG-устойчивый уровень при duty 9176 ≠ при 8824; active-low предсказывает инверсию яркости | Уровень не меняется при смене duty → duty не диммирует лампу так | Записать 8824, сравить YAVG T3 |
| **H3** EBC/VCOM coupling | GRF[0xC0] bits 23,22 или DR Gpio6 bit17 (209) меняются в T2; YAVG-ступень коррелирует | Изменений в EBC-mux/209 в T2 нет | Читать 209/EBC-mux в каждой PHOTO-паузе; искать переход до frame done |
| **H4** clock-gate delay | CLKGATE2 bit21 или PWM ctl меняются в T2 (не в T0) | gate/ctl стабильны с T0 | Reading gate+ctl в T0 vs T2; если идентичны — H4 отвернута |

**Правило интерпретации:** readback регистра =.programmed level, НЕ напряжение. Электрический вывод делать только при совпадении (register-change в T2) ∧ (YAVG-ступя в том же кадре) ∧ (состояние EBC-кадра). Один readback без оптики — не доказательство.

---
## 6. Что осталось непроверенным (для утреннего отчёта)
- Реальная роль GPIO45 (§7.4 UNKNOWN) — не декодирована ни OEM, ни Rust.
- Являются ли 50 мс и 80+300 мс тайминги требованием panel-chain или LED-цепи (§8).
- Физическое напряжение на 186/45 в момент 102.75 — нужен осциллограф или diagnostic-строимство v93 с ADC-чтением, если на RK29 есть ADC-пад для этих линий.
- Сколько тактов cpu-display реально получает матрица при незащёлкивающемся бите 21 CLKGATE3.
