# v97 · F9bX5F · 20.12.2026 12:39–12:47 МСК · физический опыт MCode

Один повтор через loader-reset.sh без записи NAND. Видимая часть Home не читается. Полосы исчезают после reset и возникают заново на Home, а не только после выключения. Верх вне кадра по согласованию. Полная геометрия, причина и совпадение с эталоном не установлены.

Локально scratch/panel/opt97.F9bX5F/. verify.log: образ b04c631d… против полного boot 5b2f88d3… (16 МиБ), 636 страниц, digest и 8 правил PASS. Камера Full HD 30 fps, crop=840:940:300:140,hflip,vflip. Два фрагмента с перерывом внутри 120 с ожидания reset. UART 115200, scripts/capture_lines.py и scripts/session-report.py, первые фрагменты строк исключены. Время относительно каждого захвата отдельно, не покадровая синхронизация.

- uart.log 154.393–154.399: equal, reset mode 5, 157 фаз, PHOTO reset. panel.mp4 PTS 140 полосы, 168 светлое поле.
- live.log 75.095 reuse; 76.005 mode 1, 54 фазы, шаг программы 400, CRC D0A5B096/E13E742D. 76.684 DONE pair_match=true, 76.697 PHOTO home. home.mp4 PTS 65 светлое поле, 80 и 110 полосы. transition.mp4 — от 72 с, 12 с, 360 кадров. Средний абсолютный перепад яркости на 4 пикселя по X/Y (Pillow L, ROI 150,40–690,790 без первых 4 строк и столбцов) 0.703/0.774 → 13.065/4.792 → 12.746/4.692. Не измерение шага DMA.
- 196.524 frame done, 196.626 CLKGATE3 000003C7 вместо 002003C7, shutdown failed. 196.872 power-key: armed. После освобождения порта reboot loader, rkflashtool v подтвердил 290X. Следующий контроль — различить выборку адресов непериодическими метками, не менять одновременно LUT и шаг.

~~~
[STREAM]
duration=234.972768
[/STREAM]
09995bf4569c18b5a3f6aaac53abd78ebfd1c7113e4f7a3da33d38c41254a29f  panel.mp4
e900016276207f737f8cb854fc04e55d6ade162eda447ddd13d483d3403b6549  home.mp4
765d40d5a6c38e630b3fa78f07f8844c514139e36f98bf93f975cf026de89a8b  uart.log
d29e0b7b3d10793c30191bf1fccd7d593ae12f9c31faa95614cefe4cad7899ba  live.log
759f228108b8a1a3f4dd1818f07ccf6d63b2b8229b9b02724c4682aa3d846ced  transition.mp4
ec7bf2150724d6e269f43e7a442bcb7eec87f4c7315dd2e1053c07bc8d4dd997  active.png
f27d85f696d240b68184cadb6d748c2827d60c30281f47ff8f607451111afa2a  reset.png
~~~
