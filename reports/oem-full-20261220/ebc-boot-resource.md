# Два встроенных кадра gRKAniData

**RA1.** В ядре OEM boot_ani_init C05A8DF0–8DFC читает через литерал C05A914C указатель grk_ani_data C042F864 → gRKAniData C0428A9C. Это K+20A9C, IMG+888DC. C05A8ED8–8EF8 копирует 60 байт заголовка; число записей +0C, начало таблицы +10h, флаг сжатия +14h. C05A8FAC–8FC4 и 90D4–90F4: шаг 68 байт, поле записи +20h задаёт размер выделения, +14h заменяется указателем. На 9040–9078 источник равен базе ресурса плюс поле записи +1Ch, длина +18h. При ненулевом флаге вызывается boot_inflate.

**RA2.** В исходных байтах обе записи x=0,y=0,w=800,h=600. Тип 0: смещение 196, длина 19246. Тип 1: смещение 19442, длина 1720. Именно вторая подходит для [предупреждения](ebc-early-frames.md). Потоки смежные и заканчиваются на границе 21162. Независимая распаковка zlib в памяти дала по 240003 байта. По [формуле копирования](ebc-boot-rectangle.md) берутся первые 240000 байт каждого, 600 строк по 400 с шагом назначения 448. Последние три байта не входят в этот прямоугольник; их назначение не установлено. Они не заполняют 28800 байт дополнения слота.

Локальные Evidence IDs. Проверяется исходное содержимое IMG, не фактическая память при загрузке и не видимость кадров. Вывод: смещение IMG и SHA-256 ресурса; тип, смещение внутри ресурса, длины до и после распаковки, хвост hex, SHA-256 копируемой части.

~~~bash
python3 -B - <<'PY'
import hashlib,struct,zlib
with open('research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img','rb') as f:f.seek(0x67e40);b=f.read(0x517828)
sha=lambda x:hashlib.sha256(x).hexdigest()
assert sha(b)=='8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c'
v=0xc0408000;u=lambda p:struct.unpack_from('<I',b,p-v)[0]
assert u(0xc05a914c)==0xc042f864 and u(0xc042f864)==0xc0428a9c
k=u(0xc042f864)-v;r=b[k:k+u(v+k)]
assert struct.unpack_from('<6I',r)==(21162,800,600,2,60,1)
print(hex(k+0x67e40),sha(r));end=196
for i in range(2):
 a=struct.unpack_from('<17I',r,60+68*i);n,q,m=a[6:9]
 assert a[:5]==(0,0,800,600,i) and q==end
 z=zlib.decompressobj();d=z.decompress(r[q:q+n])+z.flush();end=q+n
 assert z.eof and not z.unused_data and len(d)==m==240003
 print(i,q,n,m,d[240000:].hex(),sha(d[:240000]))
assert end==len(r)
PY
~~~

~~~text
0x888dc 7d97a6fcd4c5d4745673a262b3e2eb243a5fcef5a397d47e6b496ec3ea497480
0 196 19246 240003 000000 a3f161b83e6f13fca84b0e59e5582dfe99470d49f8b4fd7936ab061e1d13f5a8
1 19442 1720 240003 0f0f0f f118aa7b8c0c4779286843beb676e1e6847e25e615bb09b78a31272c5fcf0ef5
~~~
