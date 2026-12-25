# v100-marker · 20.12.2026 · физический опыт MCode

Один запуск. Полный gate RC 0 до регистрации, затем mission rules и companion mock 188/188. Архив board/our-boot.bin e039cd58128a3e194ef96c2c27a702780ce3b330cd5ec062d3dd81e4592adb62. Режим ui, marker400, VCOM 1730 по трассе (не измерение), свет 130, пауза 120000 мс. Локально scratch/panel/m100.rt1toU/: gate.log, backup/boot-part.bin, read/boot-part.bin, fresh.bin совпали между собой для трёх чтений boot (не журнала); SHA 5b2f88d3379b8226186d00a83dbfa5d80616cea655f6c6179fd40978e642b106. preflight.log PASS. write.log EOF; verify.log 636 страниц, digest и 8 применимых правил PASS, хвост неизменён. after.bin c8e530ba03a290caf582e6c2734372e892a3ef0b8d20213796ed739c9d432a78.

UART live.log через capture_lines и session-report: 98.893 PHOTO reset, 219.820 marker400, 221.582 CRC D0A5B096 / 684B0A26, stride 400, 54 фазы, 222.262 pair_match=true. Оба адреса 61293000/612CD980 на 4096 выше v97; это не строго однофакторный опыт. 222.276 PHOTO home обозначает метки, не интерфейс. 342.260 CLKGATE3 000003C7 вместо 002003C7, shutdown failed. 342.441 power-key: armed. После закрытия захвата reboot loader → 290X. Установлена v100.

Видео PTS 110,229,255 с: белое поле, затем блоки сверху, серый низ. Из корня python3 -B reports/panel-2026-12-20/v100-marker/compare.py. По приблизительным границам стекла, 1040 центров, нормировка относительно reset, четыре отражения портретной раскладки, |r| ≤0.037, по половинам ≤0.045. Ни 400, ни 448 так не распознаны. Не измерение шага. Далее проверить на тех же фото альтернативный масштаб, порядок осей и выборку по половинам, с независимой проверкой на отложенных ячейках.

~~~
0ef6092a22c9fc6ae0b0e628c678f6430e65918f3db820f59d42467c5a6cb8e2  transition.mp4
a9e134bef7f21ce286bf733e0b0368515b8253570671ed88b0fb78ea83f7ff24  reset.png
dc7d014dff180290dcedd8acb7e3f0896f903e0e0573f0b10853427c9d9af1b5  active.png
88c428d53a4ef45b39010db1ce457e402882b9c3ba5f417f92da3fd1fd164d20  late.png
b9cf9662d67b58d5b09b11f82be4716eec1125f9f214a355b8cfce5a7a48fa5a  live.log
990e2ff66aae906874ab605c3047f0c96197f2489599074ac42a9e9767acb383  run.mp4
~~~
