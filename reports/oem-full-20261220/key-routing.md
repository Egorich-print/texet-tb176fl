# teXet TB-176FL • кнопки и Android KeyEvent • 20.12.2026

[Таблица платы](input.md) K:0x4E5C90/0x4E5CA0, E-247: две записи — Power GPIO199 и Back GPIO70. У Back дополнительный код 102. Не считать все строки раскладки физическими кнопками. Ниже статическая связь по именам, не трасса доставки.

В system от 0x1053e40 SHA-256 d1b4fe25be2f530f58195d8a346c4e6cfc3333e749b5f30a9911f5bac5a64aa2 в usr/keylayout найдены rk29-keypad.kl, qwerty.kl, AVRCP.kl. SHA-256 rk29-keypad.kl 7fd83e81a628aa8e0f79f4021ab93f65584ec17287f03ccc3e368e03acce3b54. Сопоставление с парами указатель/число в lib/libui.so (SHA-256 28e6c8ecebedd849a79628c891093465daac0bc7b4f22847f3cc8e67ac2e30e5). Адреса — байтовые смещения в ELF-файле.

| Linux | Строка rk29-keypad.kl | Метка и флаг | Смещение пары | Код Android OEM |
|---:|---:|---|---|---:|
| 116 | 36 | POWER WAKE | 0x34264 | 26 |
| 158 | 12 | BACK WAKE | 0x341b4 | 4 |
| 102 | 31 | HOME WAKE | 0x341ac | 3 |
| 104 | 29 | PAGEUP WAKE_DROPPED | 0x3460c | 143 |
| 109 | 30 | PAGEDOWN WAKE_DROPPED | 0x34614 | 144 |

qwerty.kl (SHA-256 b5aeba39d9c3dd5ea8aa0c1990a3187ff609aa0ad6cba3cb5a0cb4223cd525f8) отличается: BACK WAKE_DROPPED, PAGEUP/PAGEDOWN без флагов (12, 108–109). Выбор активной раскладки, перехват системной политикой и момент генерации второго кода Back нуждаются в проверке. Отдельная lib/libinput.so в этом образе по указанному пути не найдена.

## Обработка в приложениях

Смещения от начала classes.dex соответствующего APK. Идентификаторы APK — в [истории чтения](reading-history.md).

- Home MainActivity.onKeyDown, 0x40668–0x4067a: при коде 4 возвращает true, прочие передаёт Activity.onKeyDown. Это только обработчик нажатия.
- ALReader AlReader3Activity.onKeyDown, sparse-switch 0x16dce6, таблица 0x16e28c: 143, 92 и 24 ведут к 0x16dd36; 144, 93 и 25 — к 0x16dd0a. Код 4 идёт к 0x16dd74. Это общие ветви при достижении switch, а не гарантированное действие при любых настройках.
- OrionViewerActivity.onKeyLongPress и onKeyUp вызывают processKey (0xc6046, 0xc6084). Метод читает getKeyBinding и Common.getPrefKey (0xc4ffc, 0xc5004). Есть вызовы changePage (0xc5046, 0xc506e) и Device.onKeyUp (0xc505a). Назначение конкретного кода по умолчанию не установлено.

Наличие PAGEUP/PAGEDOWN в Android и ALReader не подтверждает источник событий 104/109 на этой плате. Нажатия, переходы страниц и пробуждение в этой проверке не выполнялись.
