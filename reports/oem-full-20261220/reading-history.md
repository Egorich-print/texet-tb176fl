# teXet TB-176FL • история, прогресс и переходы Home • 20.12.2026

Статический анализ оригинала v1.0. SHA-256 system (0x1053e40, 145369088 байт) d1b4fe25be2f530f58195d8a346c4e6cfc3333e749b5f30a9911f5bac5a64aa2 проверен до разбора ext3. В app проверены 27 APK, 27 DEX; буквальные FirstRecentPath и FirstRecentPage вместе найдены в пяти. Смещения ниже — байты распакованного classes.dex конкретного APK, не адреса образа. REA/JADX, статус транспорта unverified; сопоставлено с таблицами DEX и операндами вызовов. Приложения не запускались, пользовательские XML не читались.

## Кто хранит и кто обновляет

- SystemUI.apk SHA-256 0af8ce17c6b811c4af768d583d2fd0e5aa1ecfd98e5dd509c55e996b8fb4e72b. StatusBarService.onCreate (code_item 0x8310): проверяет /data/data/com.android.systemui/shared_prefs/MyPrefsFile.xml. Вызов exists 0x840c, if-nez 0x8414 → 0x8542 обходит инициализацию при наличии файла. Иначе MyPrefsFile, edit, строковые поля трёх книг, commit 0x8504. Это начальное заполнение, не пересчёт страниц при каждом запуске. Реальный доступ процессов не установлен.
- AlReaderTexet_sign_20140218.apk SHA-256 c2d7248895e71dff26df92791f57b77f878445c91d3bb9a87769a1ed48813bf8. com.neverland.formats.AlBook.openBook01 (invoke 0x8d5e4) передаёт путь, заголовок, автора, «1», «1» и обложку в ShtampTexetFile (0x8bee8). Есть попытка сохранить обложку в /mnt/storage/BookCover…png.bnv. AlApp.setBookPosition (invoke 0x3f8dc) передаёт null вместо пути. В ветви case 6 по isDevice0() строки общего и текущего номера вычисляются как (long)(sz / getPageSize()) + 1 и (long)(book_position / getPageSize()) + 1. JADX предупреждает о порядке switch; фактическое значение device при исполнении не измерено.
- orion_viewer_0.52.2_armeabi_v7a_20140219_signal.apk SHA-256 343c134c0e927c5ad9b8a62dee44a7dc60dedfaab2c24161223495269ef2c013. TexetTB176FLDevice.onNewBook (0xc1826) передаёт openingFileName, simpleFileName, totalPages и pageNumber; onBookClose (0xc1736) — null вместо пути и значения страниц. В этом месте нет прибавления единицы. Начало нумерации Orion из этого не следует.

Обе реализации ShtampTexetFile / shtampTexetFile (Orion 0xc1884) получают createPackageContext("com.android.systemui", 2) → getSharedPreferences("MyPrefsFile", 3). На каждую позицию First/Second/Third приходятся RecentPath, RecentTitle, RecentAuthor, RecentTotalPage, RecentPage, RecentReadDate и BookCover. Запись строками, commit. Дата по локальному Time.setToNow, день/месяц/год часы:минуты. Это не свидетельство о конкретной микросхеме RTC.

Модель ветвления для исходных [A,B,C] (разные пути): A → без записи, B → [B,A,C], C → [C,A,B], D → [D,A,B]. Сравнение contentEquals по пути, не по автору или содержимому. При null меняются только FirstRecentTotalPage, FirstRecentPage, FirstRecentReadDate **без проверки пути первой книги**. Следствие: если до позднего сохранения другая читалка сменила первую книгу, метод сам не защитит от чужого прогресса. Это условный сценарий, не наблюдение сбоя.

## Home и другая история xrzReader

Home SHA-256 8f2e392d95ba56aa2528470e40d8ec575e7fb578f0dffc71b3784d4e860e00d0. MainActivity.updateBookMark (0x3e958) использует именно MyPrefsFile в контексте SystemUI, см. [первый разбор](home-apk.md). Для трёх записей вычисляет (int)(100.0 * текущая / всего), проверяет непустой путь и exists, скрывает недоступные карточки. Скрытие не означает удаления XML. notifyMediaRemove удаляет строки MediaStore аудио, видео и изображений; очистка этих предпочтений здесь не найдена. Ключи BookName/PageIndex/PageTotal тоже читаются, не равнять их с FirstRecent*.

xrzReader SHA-256 77ae68efd4e702affd47d198af11ecefc3481d47f79a2eee4e0bd062c2e9f0fb. ZLAndroidActivity.onPause (0x106a88) → saveRecentReadBook (0x105f98): getSharedPreferences("MyPrefsFile", 1) на своей Activity, CurRecentReading* отдельно от First/Second/Third, FBView.sCurIndex и sTotalpage. В DEX нет отдельного литерала com.android.systemui. Другие точки с ключами: AdobeMainActivity.onStop 0xf5bd4, BaseViewerActivity.SaveRecent 0x154cd0, CoolReader.saveRecentReadBook 0x159c8c. Совпадение имён ключей не доказывает общий файл или синхронизацию с Home.

## Библиотека и «новые»

Регистрация в initRL и initView. Все три onClick задают компонент org.geometerplus.zlibrary.ui.android / org.geometerplus.android.fbreader.library.LibraryActivity, действие VIEW и вызывают startActivity. Проверено по DEX внутренних классов MainActivity, не только по строкам; отдельный запрос JADX для вложенного класса не дал результата.

| Слушатель | code_item → вызов | Bundle |
|---|---|---|
| LibraryOnclickListener | 0x3c034 → 0x3c074 | без ViewType |
| relativeLayout_newly_added | 0x3c664 → 0x3c6c2 | ViewType=NewBooks |
| relativeLayout_recent_read_more | 0x3c6e8 → 0x3c746 | ViewType=Author |

Это исходящие параметры, не утверждение об открытой вкладке. На самом Home updateRecentAddedBook при mounted перечисляет /mnt/storage. getFileName рекурсивно обходит каталоги, кроме начинающихся с точки. Для substring(13,19) == sdcard вставляет PDF/EPUB в начало списка, вне этой ветви добавляет их в конец. Проверяются конкретные варианты регистра расширений (в том числе .odt и .ODR). Сам вызов lastModified() с отброшенным результатом не доказывает сортировку по времени. Не переносить правила этого обхода на индекс библиотеки.

## Свидетельства REA (методы)

- SystemUI onCreate ev_a6d15ed453426d5beee8cfcd1f8cd18032b6c87891cae338d86f1aee763edfa6 (ветвь проверена по DEX).
- ALReader ShtampTexetFile ev_0d0440ff3580dcd1d14f58ac042027f396914f4b1de73f800f0c17d7ed6af26e; openBook01 ev_d6a6ad810c3be4eb20efb606c1588d94574b9540b4bc88421ba46df14395730f; setBookPosition ev_716ddd039297a239a57332c6ddef6d1d5c94569257aeb96d4fa50ef7722ec329.
- Orion shtampTexetFile ev_f2c07e9ad3895e61a74439ccfa4a43671cf394b7cb48c9f09a8ddc6319e4dfb7; onNewBook ev_1eb03cb0f1be4138a269741b017be32200600ed3a0ec06ca66c73a853327a20f; onBookClose ev_aa964af863696d8e0d4cb8619f350082aad3e56e641d22059bfbe6306304e403.
- ZLAndroidActivity ev_cd6464ef14990ccf6ab0c81c953fbe644822391fc9f0bbc01e158467d877c4b4.
- Home initRL ev_4b9a217083f1aeab97836f293467df794c69fcee862d276b07dcf0aa4b237d90; initView ev_7b810ff2d6a77a3f4282524d37482f93b272a291663292e96fbfa1b177a9f019; getFileName ev_a2ea202ce5bf92dcb5dd6cd3ec6aafd0313d1c68339882a1136a293f78105392; notifyMediaRemove ev_e7401a6f4ed3e988838670c066b448e64e1a4b77271f26188df2e63e04ca1b38.
