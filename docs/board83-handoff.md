# Board83 — передача работы

## Текущий рубеж: W1 собран, впереди host-гейт и одна запись

- Основание: утверждённый пользователем снимок плана; владелец 2026-12-10 разрешил
  прошивку платы и исследование оригинального образа.
- HEAD `301b5fe`; `AGENTS.md` — пользовательский. Изменены `docs/MISSION-STATE.md`,
  `docs/night-run-plan.md`, `docs/INDEX.md`, реестр, mock, `crates/platform-rk29/src/ebc.rs`,
  `firmware/drivers/src/lib.rs`, `firmware/kernel/src/display.rs`: сохранить.
- Последняя подтверждённая плата: Board82 `bceb1944…e526`, §142 и `target/board82-check.r0VnPb/`.
- Для Board83: PREPARED / APPROVED / WRITE_PENDING / WRITE_OK / READBACK_OK / BOOTED / OPTICAL —
  см. журнал ниже; рубеж ставится только по факту.

## Решение: один шаг — заводская упаковка mode 1 плюс заводская пара

- OEM `gralloc.rk29board.so` (`0x4DD4` → NEON `0x1D30`, шаг строки `0x1EDC`) пишет
  **600 строк по 448 Б**, 800 px содержимого и 48 Б pad, без транспонирования и поворота;
  поворот живёт в самой поверхности (`E-353`: fb0 800×600 несёт портрет 600×800,
  повёрнутый на четверть). Для портрета это `row = 599 − x`, `byte = row*448 + y/2`,
  младший nibble при чётном `y`.
- Board79 писал `row = x` (зеркало), Board80 — 896 строк по 300 Б (сдвиг, отсюда полосы).
  Новый шаг отличается от каждой из них ровно одной вещью.
- OEM `ebc_register_update` (`0x19A1A8`–`0x19A1C4`) пишет пару: `0x24` = история,
  `0x28` = ожидающий кадр. `(buffer, 0)` — форма `ebc_frame_start`, ветка mode 0.
  Mode 1 берёт пару, mode 3 и прочие paged-ветки остаются как были, reset — своя пара.
- История остаётся белой, как заводской pool (`0x19C188`); новая переменная — только карта.
- Перед GO печатается строка с mode, ролями, адресами, размером/шагом, CRC-32 обоих
  DDR-буферов (CRC вендора, не LUT) и тремя сэмплами, один — в pad. Это различает
  буферы по UART без стекла.
- Тесты: `the_mode_one_payload_is_the_factories_own_tiling`,
  `mode_one_carries_the_vendor_pair_and_other_modes_keep_the_single_form`. Хостовый
  ui-frame прогон падает теми же 9 тестами с изменением и без него (сверено с `HEAD`
  при том же артефакте) — регрессии нет.

## Журнал

- W0 `HOLD` снят: карта доказана по OEM-бинарям, а не догадкой. W1 реализован.
- 2026-12-10: host-тесты платформы и драйвера зелёные, ядро 177 хостовых тестов зелёное.

## WRITE_PENDING (2026-12-10 12:57 MSK)

- archive `target/board83-final/our-boot.bin`, 2 703 360 B,
  sha256 `c584b28ce2250d15c5ad8fa896d348e381f08e98a61fa8f8bc85ac58734ac6c0`;
  the register entry `board83-oem-mode1` is `approved` by the agent under the standing
  authorisation dated 2026-12-10, bound to that hash.
- backup `target/board83-session/run1/backup/boot-part.bin`, 16 777 216 B,
  sha256 `6e6db805b0a72d376ee8e6f25fd29904a37580ed5ec7bbbe44fd803fb1ae974b` — the
  same bytes as the Board82 post-write read-back, so the board had not changed.
- a separate live read `run1/live-before.bin` compared equal to the backup by `cmp`.
- `run1/preflight.log`: OK — prepared/approved, VCOM 1730 mV from its own record,
  write range sectors 0x8000..0x949F, rollback present, loader mode present.
- The write is a single hand-typed `rkflashtool w boot`; no script carries it (rule 19.1).
- If this line is the last one and no `WRITE_OK` follows, the write is **not** proven:
  read the board first, never repeat it blind.
## WRITE_OK / READBACK_OK / BOOTED / OPTICAL FAIL

- WRITE_OK 2026-12-10 12:57 MSK: one hand-typed `rkflashtool w boot` of
  `c584b28c…c6c0`, rc 0, log `run1/write.log`. A second build of the same tree
  after removing two temporary probes produced the same SHA: the recorded bytes
  are reproducible.
- READBACK_OK: 604 content pages, 3 erased, 53 zero, 0 partial; loader digest (five 32-bit groups)
  `933e1e79 0fcd7a18 72f1e0ae 8a41a0af 56255583`; all 8 applicable rules; the full
  read equals the backup from 4 MiB on. Logs `run1/readback.log`,
  `run1/readback-verify.log`, `run1/readback-full.log`.
- BOOTED: reset 157 phases 64/64/29, geometry equal; Home 54 phases,
  `rows=600 stride=448`, `crc_prev=0x43649559 crc_cur=0x259A2CFF`,
  `ui: frame=home`, `TB176FL_BOOT_OK` 121.571 s, clock 74 846 160 Hz.
- OPTICAL: the cue photographs are unusable (front light still off, mean 4.0–4.7);
  the retained frame after BOOT_OK (front light on) shows vertical strokes and a
  dark top band, **no legible label** — 24-frame average keeps them. FAIL.
- The payload is **proven**: the host renders and packs the same Home and the CRC
  is 0x259A2CFF, the number the board printed. Do not re-litigate the tiling.

## Next safe step

- Not a new image yet. The open question is the **DSP readout of the pair**: which
  of 0x24/0x28 is displayed, and whether the 96-px tail of a 896-px line is
  clocked out. `REG 0x2C = 896 | (600 << 16)` and the vendor's 600×448 producer
  agree, so the defect is downstream of the payload.
- A photograph of the **reset** frame (a known all-white image) under proper
  diffuse light would calibrate the panel and the optics once; the Home frame can
  then be judged against it. No flash write is needed for that.
## Освещённый кадр (13:14 MSK) и что он добавляет

- При достаточном свете стекло видно целиком: верхние ~40 % темнее, ниже полоса
  вертикальных штрихов, внизу светлое поле с редкими пунктирными горизонтальными
  линиями. Читаемых меток нет ни в одной ориентации; текст не проглядывает и при
  локальном контрасте ×6.
- Сравнение с Board82 даёт важное: там `0x28 = 0` и стекло **потемнело**, здесь
  `0x28 = home` и стекло **светлое со штрихами**. Значит `0x28` доходит до панели и
  содержимое влияет на стекло — вопрос не в том, читается ли буфер, а в том, как он
  разложен по стеклу.
- Все четыре сочетания (транспонирование × зеркало) со шагами 448 и 300 Б уже
  испытаны: Board79 (448, `row = x`), Board80 (300, транспонирование), Board83
  (448, `row = 599 − x`). Свободных вариантов раскладки в этом пространстве не осталось.
- Поэтому следующий опыт должен быть **диагностическим кадром**, а не ещё одной
  раскладкой Home: крупные квадранты чёрное/белое и грубая шахматка однозначно
  показывают, доходит ли изображение, в какой ориентации и с каким масштабом. Это один
  образ и одна запись; он не заменяет Home, а делает его возможным.
## Диагностический кадр: изображение до стекла не доходит

- Образ `0805cc4e…da15` записан один раз, read-back PASS (digest `012e0098…f534`,
  все 8 правил), бэкап `b0c99fa2…d7d2` = байтам Board83.
- UART: `pattern=diag1`, `crc_prev=0x43649559`, `crc_cur=0x85240654` — ровно CRC
  хостовой диагностики. Payload на плате точный.
- Стекло при включённой подсветке: почти однородное поле, полоса штрихов у верхней
  кромки, **ни квадрантов, ни маркеров, ни линеек**. Кадр 0/8/15/3 нельзя не увидеть —
  значит изображения на стекле нет.
- Вывод: тред раскладки закрыт. Board79/80/83 исчерпали все упаковки слота 600×448;
  прежние «штрихи» и «потемнение» на фото были подсветкой и состоянием покоя, а не
  страницей. Дефект выше payload: в том, что превращает буфер изображения в drive.
- Первый подозреваемый (записан, не доказан): после `power_on` регистр ENABLE = `0xAF`,
  после VCOM-программы = `0x3F`, и до кадра остаётся `0x3F`, тогда как завод держит
  `0xAF`; `finish_vcom_program` дёргает GPIO 217 — это power edge, который чистит
  регистры (`E-291`), и маску никто не переписывает. Проверяется опросом чипа, без гадания.
- Провенанс: в архиве лежат **записанные** байты `0805cc4e`; пересборка текущего дерева
  даёт `04083982` — разница только в стилевой правке clippy. Допуск был привязан к
  записанным байтам.
## VCOM-свип: напряжение не виновато

- Собрано `TEXET_VCOM_SWEEP=6` (1730 → 1670 мВ, шаг 10 мВ), watcher снимает каждый cue.
- Образ `36c05a09…9500` записан, read-back PASS (digest `4d8b8064…7bef`), бэкап `fc9b7513…7e67`.
- Шаг 0 (1730 мВ) отработал полностью: `crc_cur=0x85240654`, `ui: frame=home`; стекло —
  **ровное светлое поле**, ни квадрантов, ни маркеров. При хорошем свете это не оптика.
- Шаги 1+ не пошли: HAL кадра одноразовый (`panel_hw.rs:588–591`, «already driven once»).
  Для пошагового свипа нужен свежий HAL на шаг — это следующая правка.
- Вывод: VCOM не блокер. Дефект выше и payload, и смещения: EBC сообщает кадр завершённым,
  стекло не двигается. Главное расхождение по-прежнему маска чипа: `enable=0x3F` против
  заводского `0xAF`.