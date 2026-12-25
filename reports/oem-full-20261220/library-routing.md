# teXet TB-176FL • переходы в xrzReader • 20.12.2026

При создании LibraryActivity кнопка «Ещё» блока недавних из [Home](reading-history.md) ведёт к выбору byAuthor, а не recent. Ниже смещения байтов от начала распакованного classes.dex. Повторно вычислены SHA-256 APK xrzReader 77ae68efd4e702affd47d198af11ecefc3481d47f79a2eee4e0bd062c2e9f0fb и DEX d0c1f44f9528241672e2914720c47b42a1447816277a291bd817e5b51b80abf9; совпадают с [разбором индекса](library-index.md).

## Вход

org.geometerplus.android.fbreader.library.LibraryActivity.onCreate: 0x1368ec–f4 задаёт v11=5, v10=4, v8=1, v7=0; 0x136b92–9e читает строку ViewType. Это не числовое поле ViewType, участвующее в переключении отображения. Значение FunMenuIndex передаётся в setClickListViewItem, switch 0x13610e.

| Источник | Extra | Вызов | Индекс → ключ и адрес |
|---|---|---|---|
| Библиотека Home | отсутствует | 0x136d06 | 0 → byTitle 0x136140 |
| Ещё у недавних | Author | 0x136cea | 1 → byAuthor 0x136160 |
| Ещё у новых | NewBooks | 0x136cc2 | 5 → newbook 0x1361d4 |
| Отдельная поддерживаемая ветвь | Recent | 0x136bb6 | 4 → recent 0x1361ba |

NewBooks вызывает Thread.sleep(500) в onCreate (0x136cb4–b8), после InterruptedException также идёт к выбору. Это не проверка окончания индексации. Метод сбрасывает PageIndex в 1, получает getRootTree → getSubTree(ключ) (0x136118–120), при отсутствии книги у узла вызывает openTree (0x136214), иначе showBookInfo. Другие ключи switch: 2 byTag, 3 favorites, 11 mark. Это вывод о выборе при onCreate, не наблюдение кадров, повторного использования Activity или намерений разработчика.

## Открытие документа

LibraryActivity.openCurFile → openCurBook (invoke 0x135ed2, code_item 0x135cbc). Сравнение по нижнему регистру; URI строится по исходному пути.

- PRC, DOC, DOCX, FB2, TXT, MOBI, RTF, FBZ, EPUB, ODT, PDB, TCR, HTM, HTML: явный компонент com.neverland.alreader / com.neverland.alr.AlReader3Activity (0x135dd2–d6), VIEW, file://, флаги 0x10000000 и 0x04000000. Это маршрутизация, не тест поддержки декодером.
- DJV/DJVU, PDF, XPS, CBZ и остаточная ветвь сходятся в OpenMiniTypeFile (0x135e92 и 0x135ea4). Неявный VIEW, Uri.fromFile и setDataAndType, флаг 0x10000000, исключение startActivity перехватывается без сообщения. Нельзя объявить Orion гарантированным получателем.
- MyIntent.GetMIMEType (0xd1804–d1884): расширение с последней точки в нижнем регистре, поиск в MIME_MapTable, исходное значение */*. В MyIntent.<clinit> 0xd1736–d17ae: PDF → application/pdf, DJV и DJVU → application/djvu, XPS → application/oxps, CBZ → application/x-cbz.

REA/JADX, сверка инструкций локальным libindex/d.py. Свидетельства: onCreate ev_1ebf278ed6bf7fb169a356dcbd18184d7a726b3d095c13dad5547c4dd24a740f; openCurBook ev_921c2486702334ae600f78da1bf8ae0c762ace33441947ab588aa9ad6b807805; OpenMiniTypeFile ev_cf2980f80821ac68642e2985fbea9a02e7cee46981f5087f231b37109c31c26d. Только статика этой цепочки, без запуска APK.
