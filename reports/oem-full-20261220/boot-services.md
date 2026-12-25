# teXet TB-176FL • правила загрузки и наличие служб • 20.12.2026

Оригинал v1.0, проверен SHA-256 1804e8b441945b903fc1889c8f8076f98cf1f247647746cf773b7976b884665c. Boot gzip CPIO от 0x57fe40, 669120 байт. Сопоставлены первые пути после имени service в двух rc с каталогом ramdisk и ext3 system от 0x1053e40. Это проверка наличия записей, не прав исполнения, зависимостей или фактического запуска. Строки ниже с единицы, включая комментарии.

## Устройства и этапы

- init.rc:1–2 — early-init запускает ueventd; секции init, fs, post-fs, boot начинаются на 4, 114, 121, 203. В boot строка 294 задаёт режим 0777 для /dev/ebc, 296 назначает system:system владельцем /sys/class/backlight/rk28_bl/brightness. Значение яркости эта команда не задаёт. Обе команды предшествуют class_start default (315). Успех зависит от наличия узлов. См. [открытие EBC](framebuffer-start.md).
- ueventd.rc:32 — /dev/input/* 0660 root:input. В init.rk29board.rc:43–47 явно меняется владелец event1…event5 на system:system, но не event0. Исторически event1 соответствовал сенсору, event0 кнопкам ([ввод](input.md)). При повторном создании узла результат может измениться. Профиль ueventd.rk29board.rc описывает в том числе galcore, видео, VPU, датчики и последовательные порты; отдельной записи EBC в нём нет.

## 28 объявлений: 24 пути найдены, 4 отсутствуют

В init.rc 16 service, в init.rk29board.rc 12. У следующих четырёх отсутствует указанный путь в system:

| Источник | Имя | Путь | Опции |
|---|---|---|---|
| init.rc:432 | flash_recovery | /system/bin/flash_image | oneshot |
| init.rk29board.rc:66 | hostapd | /system/bin/hostapd | disabled, oneshot |
| init.rk29board.rc:112 | akmd | /system/bin/akmd8975 | oneshot |
| init.rk29board.rc:119 | hdmi | /system/bin/hdmi_init | oneshot |

oneshot ограничивает перезапуск, не равнозначен disabled. У трёх из четырёх нет disabled; запуск по классу может закончиться ошибкой отсутствующего файла. Запись flash_recovery не свидетельствует о записи раздела. В профиле платы bt_mac, wpa_supplicant, dhcpcd, hciattach, hcitool, wlan_loader объявлены с disabled и oneshot; их пути найдены. Это не доказательство наличия радиомодуля.

## Ветка BQ27510

init.rk29board.rc:107 — init_bq27510, oneshot без disabled. /init_battery.sh содержит интерпретатор /system/bin/sh и относительный вызов ./system/xbin/script_parse. Оба файла найдены при разрешении от корня. В программе есть строки обоих путей ниже и сообщения о калибровке. В system/etc действительно присутствуют оба файла. Не установлено, выполняется ли ветвь на книге; наличие ресурсов не отменяет [данные о батарейном ADC](power.md). Программа и сценарий не запускались.

## SHA-256

- init.rc 1c55dc19301c5e0d11cd0c30c758283fc8a3703b9aa4d684ba391c7ccfd47434
- init.rk29board.rc 404b93adf5037df6554fccfcf0d5cff5c95334403dd5532fa035a83d1b8480fc
- ueventd.rc 8e54b52eec4040c841a20275165b7bc5ccf2ce53c784965c956be0ca4e702bc2
- ueventd.rk29board.rc 21f6249b570db2cf088267048fe605e299c8cbd7e63d65162c03220b49f44e57
- init_battery.sh 0c9609ee6a2ceb370991cf210e715ac136a03696a296d48f83ce9672ca74134f
- script_parse (9676 Б) be2bbe18b582725a78dfebe129302cba0778f6f06ec56126bc0b3e375b270803
- rockchip_bq27510.bqfs (191123 Б) 7e45bdf484e840b6669e0dbda89a6489f4849261ee194e1d9bea50be7e052c34
- rockchip_bq27510.dffs (6443 Б) 0d4bf59930a92f8e2a43355b683d7ee144c69468e70bbb1466fe6f16a214a6b1
