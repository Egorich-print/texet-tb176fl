# teXet TB-176FL • пробуждение и RTC • 20.12.2026

Код 143 в Linux и код 143 в Android означают разные события. При выборе rk29-keypad.kl получаем:

| Linux EV_KEY | Строка .kl | Метка | Код Android | Пара в libui.so |
|---:|---:|---|---:|---|
| 143 | 39 | WAKEUP | 148 | 0x34634 |
| 196 | 41 | RTC_WAKEUP | 149 | 0x3463c |
| 104 | 29 | PAGEUP | 143 | 0x3460c |

Все три строки имеют WAKE_DROPPED. В qwerty.kl и AVRCP.kl эти две метки пробуждения не найдены. Строка WAKEUP по 0x2f005 — суффикс RTC_WAKEUP по 0x2f001; различаются адреса указателей и числа в таблице. См. [коды приложений](key-routing.md).

## Ядро

VA ARM, база 0xc0408000. Обе функции проверяют указатель на input device из 0xc11bd7c8 и при нуле возвращаются. Иначе вызывают input_event (0xc06848a8): EV_KEY с 1, SYN_REPORT, EV_KEY с 0, SYN_REPORT.

- rk28_send_wakeup_key (0xc06869cc): код 143, вызовы 0xc06869f8, 0xc0686a0c, 0xc0686a20, 0xc0686a38. Перед первым событием пишет 1 в 0xc0950468 (0xc06869f4). Прямые ARM-переходы найдены в usb_detect_do_wakeup (0xc0443414), battery_low_handler (0xc0693404), rk29_sdmmc_interrupt (0xc06adc24). Это места потенциального вызова, не список фактических пробуждений.
- hym8563_wakeup_irq читает 0xc0950468 (0xc068caf8), но пишет 1 в другой байт 0xc11bdba8 (0xc068cb0c). В 0xc068cb1c вызывает rk28_send_wakeup_rtc (0xc0686964): код 196, вызовы 0xc0686984, 0xc0686998, 0xc06869ac, 0xc06869c4. Это не ветвь обычного WAKEUP. Из неё нельзя вывести ни обязательное включение, ни обязательное отключение [подсветки](gpio186-wake.md).

## Источники и пределы

Image SHA-256 8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c; system d1b4fe25be2f530f58195d8a346c4e6cfc3333e749b5f30a9911f5bac5a64aa2; libui.so 28e6c8ecebedd849a79628c891093465daac0bc7b4f22847f3cc8e67ac2e30e5. Проверены ARM-инструкции и kallsyms, файлы usr/keylayout и пары метка/код в ELF. Доставка в Android и реакция приложений не наблюдались.
