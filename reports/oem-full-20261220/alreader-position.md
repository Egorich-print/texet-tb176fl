# ALReader • восстановление позиции • teXet TB-176FL • 20.12.2026

Источник: AlReaderTexet_sign_20140218.apk SHA-256 c2d7248895e71dff26df92791f57b77f878445c91d3bb9a87769a1ed48813bf8; classes.dex 1193340f7a9a84911515d2ff94835af465fc8398f82b3fccae18f77d85488803. Смещения — байты распакованного DEX. Статический анализ, без чтения пользовательской БД.

## Ключ и восстановление

WorkDB.<init> ссылается на alreader.db (0x7ce3e). В AlBook.openBook01 вызовы ActiveFile.getFullName → WorkDB.getIDByName (0x8caf2–0x8cafa). AlFiles.getFullName берёт fileName, при наличии parent вызывает его getFullName рекурсивно, есть ветвь с разделителем : (0x894cc–0x89508). Не подменять внутреннее имя каноническим путём ОС.

Запрос 0x7d0b0: SELECT _id FROM RLIST WHERE FNAME = ? LIMIT 1 OFFSET 0. Размер не участвует в этом сравнении. При ID != −1 вызов getBookInfo1 (0x8cb40) читает FNAME, POS, CP, TM по _id (0x7cfe0). В случае непустого результата cursor.getInt(1) → DBBookInfo.position → AlBook.book_position (0x8cb50–0x8cb58). На участке 0x8cf50–0x8cf66 при book_position >= book_size позиция сбрасывается в ноль. Это сравнение внутренних величин, не доказательство единиц в байтах файла.

## Запись и страницы

AlApp.setBookPosition берёт book_position (0x3f3f0) и вызывает WorkDB.saveFileInfo01 (0x3f3f4). Он и saveFileInfoNoLock идут в saveNeedFileInfo1 (0x7d434, 0x7d478). В обеих ветвях POS передаётся как Integer.toString(pos), далее SQLiteDatabase.insert (0x7d55c) либо update (0x7d5ee). Это не указание типа колонки.

Для [Home](reading-history.md) в ветви teXet расчёт иной: целая часть book_position / getPageSize() плюс единица. AlReader3Activity.getPageSize читает настройку 0x7f090006, switch 0x16a4f2: 9 → 512, 10 → 1024, 11 → 2048, 12 → 4096. В прочих случаях calcVisual.getPageSize (0x16a4fc) возвращает aPageSize (0x855fc), при результате <1 берётся 1024.

Пример по формуле: POS=2048 при делителе 512 даёт страницу 5, при 1024 — 3. Изменение номера не требует изменения POS. Не прослежена зависимость aPageSize от конкретного шрифта. В отличие от [Orion](orion-position.md), при смене полного имени старую запись не найдёт именно этот запрос; возможные другие способы переноса позиции не исключены.

## REA/JADX • com.neverland.alr.WorkDB

- getIDByName ev_54863c000b53a09444d64b848806e2ae29a2600691a447407873581fe24d4e5c
- getBookInfo1 ev_5efcfe77efa95c1e3414ab9cd8d791c08fe1497ae5b3f7cbf751e0e86fb512b6
- saveNeedFileInfo1 ev_481f579116ca354cfc035a7e03e06853828fc03dfcecb7d03e100b4f5a8878c2
