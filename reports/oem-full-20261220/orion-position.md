# Orion Viewer • восстановление документа • teXet TB-176FL • 20.12.2026

Orion восстанавливает позицию из собственного XML, а не из трёх карточек Home. Источник: [заводской Orion](orion-manifest.md), APK SHA-256 343c134c0e927c5ad9b8a62dee44a7dc60dedfaab2c24161223495269ef2c013, classes.dex SHA-256 56470306ac8862d95d2c592e3e822674cf6ffa9f7c310974d44919ac0f1a8d14. Смещения — байты распакованного DEX.

## Ключ и восстановление

OrionViewerActivity.openFile → LastPageInfo.loadBookParameters (0xc63b8). Имя после последнего / (0x8a5f0–0x8a5f4), включая расширение, затем точка, File.length() в байтах и .xml. Например, для /mnt/storage/A/manual.pdf длиной 12345 Б ключ manual.pdf.12345.xml. Вызов load (0x8a660) → openFileInput (0x8a2fa), XmlPullParser и сопоставление тегов с полями. При неуспешной загрузке создаётся новый LastPageInfo с настройками zoom, contrast, walkOrder и pageLayout из глобальных параметров (0x8a68e–0x8a6b2). Полный путь присваивается openingFileName отдельно (0x8a6ba).

Вызов Controller.init (0xc6458) → LastPageInfo.pageNumber → LayoutStrategy.reset (0xb776a–0xb776e); далее восстанавливается смещение X (0xb777c–0xb7780). Device.onNewBook вызывается отдельно (0xc654e).

## Сохранение и передача Home

OrionViewerActivity.onPause → saveData (0xc62fe) → Controller.serialize (0xc50b0) → LastPageInfo.save (0xc50ba). Контроллер переносит newOffsetX/Y, pageNumber без прибавления единицы и screenOrientation (0xb7ae6–0xb7b0a); SimpleLayoutStrategy.serialize передаёт также размеры экрана и масштаб (0xb9cdc, 0xb9ce4, 0xb9d2c). LastPageInfo.save применяет XmlSerializer и перебор полей, openFileOutput(fileData, 0) в 0x8a7d8. Это внутреннее хранилище приложения. Абсолютный путь на устройстве не наблюдался.

В destroyContollerAndBook (написание в DEX) есть отдельный вызов Device.onBookClose (0xc5214). У профиля TexetTB176FLDevice он передаёт страницы для [истории SystemUI](reading-history.md). Запись XML при паузе не означает одновременного обновления Home.

## Следствия из формулы, не физический тест

- При смене каталога без смены имени и длины ключ сохраняется. Два разных документа одинаковой длины с одинаковым именем в разных каталогах используют одно имя состояния.
- Переименование или изменение размера меняет ключ. Из этого не следует удаление старого XML.
- История Home различает пути, а имя XML Orion — нет. Общее имя XML ещё не доказывает конкретный эффект при открытии или успешную запись.

## REA/JADX

- loadBookParameters ev_51cded1f8d0c020331e7f2ef6e26d9c4219f27f7c8b8f4228949ae48aa922b3e
- load ev_4e840246eef280d7d325de31542f372dc1dc98c486a2f08a5d02253414c6ef25
- save ev_14c49a69ccdff971e35b02d637ea1126602cac16be30180814284ec6559f16ed
- saveData ev_fb9908bd6ad6c460fa7a981e048a711c8ecbbbc64a59efb3d8bb601e697f9791
- onPause ev_06074ce976eca7511a1a445895c054f347564a6dd91d192e9917f532de8b9615

Статический анализ, адреса сверены по инструкциям. Приложение не запускалось, пользовательские файлы не читались.
