# 21.12.2026 · Реконструкция архивов boot до и после v101

BR1. Для v100 заменены на FF нулевые страницы [0x1000,0x4000), для v101 только [0x2000,0x4000). Прочие страницы контейнера сохранены, включая нулевые. Замена всех нулевых страниц на FF не воспроизводит архив. От каждого EOF до 0x400000 — FF.

BR2. [0x400000,0x5C0000) совпадает с IMG [0x463E40,0x623E40); затем FF до 0x600000. Далее пять участков по 2 МиБ: 2048 слов LE32 от 0 до 2047, затем FF. Это наблюдаемая структура, не доказательство назначения таблиц или размера стирания.

BR3. Каждый результат сравнивается с архивом только после формирования. Параметры подобраны по архиву; не независимый прогноз. Слева SHA-256 образа, справа реконструкции 16 МиБ. Равенство доказывает восстановимость файлов, но не запись в NAND, поведение при отказе или безопасность отката. HOLD остаётся. См. [разбор](rockusb.md) и [ограничения](hold-review.md).

~~~text
100 e039cd58128a3e194ef96c2c27a702780ce3b330cd5ec062d3dd81e4592adb62 c8e530ba03a290caf582e6c2734372e892a3ef0b8d20213796ed739c9d432a78 True
101 9bacd340247f02750e978b0a60a2f9fedcbac576062309a7ab047c51582cf80e 2b2162dd79db2c499ada1b7cb1f29df628d31ae0c03ecc7c4836a41c4e996a42 True
~~~

~~~bash
python3 -B - <<'PY'
from pathlib import Path as P
import hashlib,struct
h=lambda x: hashlib.sha256(x).hexdigest()
f=P('research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img').read_bytes()
assert h(f)=='1804e8b441945b903fc1889c8f8076f98cf1f247647746cf773b7976b884665c'
ff=lambda n:bytes([255])*n
tail=f[0x463e40:0x623e40]+ff(0x40000)+(struct.pack('<2048I',*range(2048))+ff(0x1fe000))*5
for v,name,j in [(100,'backup/boot-part.bin',4096),(101,'after.bin',8192)]:
 i=P(f'reports/panel-2026-12-20/v{v}-marker/board/our-boot.bin').read_bytes()
 assert i[4096:16384]==bytes(12288)
 x=i[:j]+ff(16384-j)+i[16384:]+ff(0x400000-len(i))+tail
 b=(P('scratch/panel/m101.4orsgs')/name).read_bytes()
 print(v,h(i),h(x),x==b)
 assert len(x)==16777216 and x==b
PY
~~~
