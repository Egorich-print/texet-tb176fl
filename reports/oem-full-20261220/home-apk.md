# Заводской Home: чтение истории и открытие книги

Статический анализ OEM v1.0, /system/app/EbookReader_bk6024fl_TEXET-new_0226.apk, SHA-256 8f2e392d95ba56aa2528470e40d8ec575e7fb578f0dffc71b3784d4e860e00d0. REA Reverse Engineering / JADX 0.7.1, xrz.com.android.MainActivity. Имена методов дополнительно сверены по method_ids classes.dex. Не запускалось.

- updateBookMark создаёт контекст com.android.systemui (флаг 2), открывает SharedPreferences(PREFS_NAME, 3). Для первой позиции берутся FirstRecentPath, FirstRecentTitle, FirstRecentAuthor, FirstRecentPage, FirstRecentTotalPage, FirstRecentReadDate. Даты и счётчики страниц присутствуют для трёх позиций. Это чтение настроек другого пакета, не доказательство того, кто именно их заполняет.
- updateRecentAddedBook проверяет mounted и перечисляет файлы listFiles(). Новые поступления нельзя отождествлять с историей чтения.
- openCurBook содержит явный переход к com.neverland.alreader / com.neverland.alr.AlReader3Activity с android.intent.action.VIEW и file:// + path. Наличие этого пути не означает, что он единственный для всех форматов.
- onResume ставит runnableSDcard с задержкой 150 мс, вызывает WifiListener, выводит в viewtime дату в системном формате. Это не свидетельство отображения часов с минутами. В DEX есть строка org.geometerplus.android.fbreader.library.LibraryActivity, но одной строки недостаточно для установления точного обработчика перехода и индексирования.

## REA Evidence IDs

- MainActivity ev_8d6759580ed77d71e6e1b147fe5bab8719e856a011c81e681cc02dbdd1d85daf
- updateBookMark ev_f63878dc570ce9714777b750d4292aababbe6cd0e563733804e6d9dda0856602
- updateRecentAddedBook ev_6a0e6ec633072e84e94b715ff676bc41e2913e3fb9a426db206101f8acfef0ab
- openCurBook ev_330850f93bc9979475ea42d03e497a1bf287e327646d576907b3951232bb9049
- onResume ev_5cb4e5de627b23a2a505b57cd2cc6be67798b8843907cec4c031ce077a84f5e0
