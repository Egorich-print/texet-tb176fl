# teXet TB-176FL • обработчик документов Orion • 20.12.2026

Для четырёх конкретных MIME из [LibraryActivity.OpenMiniTypeFile](library-routing.md) в заводском system/app найден один кандидат: universe.constellation.orion.viewer.OrionViewerActivity. xrzReader не указывает этот компонент явно.

## Проверка охвата

Из оригинала v1.0 взят ext3 от 0x1053e40 длиной 145369088 байт, SHA-256 d1b4fe25be2f530f58195d8a346c4e6cfc3333e749b5f30a9911f5bac5a64aa2. Без монтирования прочитаны AndroidManifest.xml всех 27 APK непосредственно в app. В каждом бинарном XML проверены длина, вложенность и закрытие элементов. Из 173 intent-filter у activity и activity-alias 39 содержат android.intent.action.VIEW. Для каждого проверялись MIME внутри того же фильтра, включая application/* и */*. Только один совпал хотя бы по одному из четырёх типов; он же совпал по всем четырём. Результат не относится к запросу с неизвестным типом */*.

## Получатель

orion_viewer_0.52.2_armeabi_v7a_20140219_signal.apk, SHA-256 343c134c0e927c5ad9b8a62dee44a7dc60dedfaab2c24161223495269ef2c013. REA inspect_android_package ev_6645946a3a0a2d1f03d3f8e53c5923e2b5560fbe2319a3177984a54edc120032. SHA-256 AndroidManifest.xml 7682f7671befee1c9515e3ecfa9924441cc10ac625b84aa49e6df12b09b3168c совпал в образе и локальной копии. Адреса — байты распакованного AXML, не DEX.

Пакет 0xdc4, versionCode 78. У .OrionViewerActivity фильтр 0x11b4: android.intent.action.VIEW 0x1228, android.intent.category.DEFAULT 0x1278, схемы file 0x12c8 и content 0x1318. Ограничений пути и хоста в данном фильтре нет.

| Расширение xrzReader | MIME | data в AXML |
|---|---|---|
| DJV, DJVU | application/djvu | 0x1408 |
| PDF | application/pdf | 0x14a8 |
| XPS | application/oxps | 0x1548 |
| CBZ | application/x-cbz | 0x1598 |

Дополнительно фильтр принимает image/vnd.djvu, image/x-djvu, application/vnd.djvu и application/vnd.ms-xpsdocument. Это альтернативы, а не значения, которые передаёт исследованный метод библиотеки.

Граница вывода: проверены декларации заводского набора и параметры отправителя. Не проверялись установленные обновления, состояние PackageManager, фактическое разрешение Intent и успешность декодирования документа. [Передача прогресса из Orion в Home](reading-history.md) — отдельная цепочка, не доказательство запуска.
