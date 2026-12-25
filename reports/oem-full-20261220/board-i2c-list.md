# I²C: пять объявлений платы на четырёх шинах

Локальные Evidence IDs, OEM v1.0, VA ядра A32. Продолжение [BDL](board-device-list.md). Номера шин и поля — по исходным значениям IMG, не результат опроса.

**BI2C1.** В machine_rk29_board_init C040E2AC загружает r4=C08ED000. На C040E2E0/F0 и C040E300/10 четыре вызова i2c_register_board_info. Номера шин берутся из r4+28h/44h/60h/7Ch; указатели из C040E3AC…B8, количества 1/2/1/1. Порядок ниже: шина, адрес, имя, VA записи, +18h, +20h.

~~~text
0 0x51 rtc_hym8563 0xc0426b00 0x0 3
1 0x68 tps65185 0xc0426b28 0x0 0
1 0x3d encrypt 0xc0426b50 0x0 0
2 0x71 cytts_touch 0xc0426b78 0x0 2
3 0x5b act8931 0xc0426ba0 0xc08ed330 0
~~~

**BI2C2.** C041AF64–90 копирует 16+16+8 байт и увеличивает смещение на 28h. В i2c_new_device C068E59C–D4 имя ограничено 20 байтами; полуслова +14h и +16h переходят в клиент +0 и +2, слово +18h в +68h, +20h и +24h в +C8h и +CCh. У ACT8931 +18h указывает на данные платы C08ED330. У сенсора +20h равно 2, не готовый номер Linux IRQ 102 (см. [разбор IRQ](touch-irq.md)). Не переносить это преобразование на RTC без проверки его драйвера.

**BI2C3.** Архивный текст research/boot/live/factory-boot-20261109.txt:79–80 и 88 сообщает о probe и инициализации ACT8931, строка 124 — ID=65 TPS65185r1p2, строки 180–183 — inferpoint и путь cytts_touch на i2c-2/2-0071. Это не новый эксперимент. Вторая запись шины 1 имеет имя encrypt; из таблицы не следуют её функция, физическое присутствие или успешный обмен. Вызовы регистрации сведений не проверяют ответы самих периферийных устройств.

## Воспроизведение из корня проекта

~~~bash
python3 -B - <<'PY'
import sys,io,hashlib
from unittest.mock import patch
from pathlib import Path
sys.path[:0]=['tools/kernel-recover','scratch/oem-full-20261220/libindex'];from ext3 import Ext3
with open('research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img','rb') as f:f.seek(0x1053e40);s=f.read(145369088)
sha=lambda x:hashlib.sha256(x).hexdigest()
assert sha(s)=='d1b4fe25be2f530f58195d8a346c4e6cfc3333e749b5f30a9911f5bac5a64aa2'
with patch('builtins.open',return_value=io.BytesIO(s)):fs=Ext3('system')
import struct,capstone as c,re,zipfile
import recover_factory_kernel as rf
with open('research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img','rb') as f:f.seek(0x67e40);k=f.read(0x517828)
assert sha(k)=='8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c'
a=rf.find_kallsyms_array(k);v=0xc0408000;sy=dict(zip(a['addrs'],a['plain']));u=lambda x:struct.unpack_from('<I',k,x-v)[0]
base=u(0xc040e39c);assert base==0xc08ed000
rows=[]
for i,count in enumerate([1,2,1,1]):
 bus=u(base+0x28+28*i)
 for j in range(count):
  x=u(0xc040e3ac+i*4)+40*j
  name,flags,addr,data,b,c20,c24=struct.unpack_from('<20sHH4I',k,x-v)
  assert (flags,b,c24)==(0,0,0)
  rows.append((bus,addr));print(bus,hex(addr),name.split(bytes(1))[0].decode(),hex(x),hex(data),c20)
assert rows==[(0,81),(1,104),(1,61),(2,113),(3,91)]
for l,h in [(0xc040e2a8,0xc040e314),(0xc041af0c,0xc041afb8),(0xc068e570,0xc068e5f8)]:
 for i in c.Cs(c.CS_ARCH_ARM,0).disasm(k[l-v:h-v],l):
  t=i.op_str;print(hex(i.address),i.mnemonic,sy.get(int(t[1:],16),t) if t.startswith('#0x') else t)
PY
~~~
