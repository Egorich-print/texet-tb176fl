# alarm_ioctl: чтение времени по типу запроса

OEM v1.0, VA A32 ядра, локальные Evidence IDs. Продолжение [RTCE](rtc-elapsed.md).

**RTCTM1.** В alarm_ioctl C068BC7C извлекает биты 7:4 команды. Значения 5…15 отвергаются до выбора операции (C068BC90 → C068BDF8, −22). После очистки этих битов сравнение с 40086104h переводит управление на C068C284. Таблица LE32 на C068C294 индексируется типом минус 2 с беззнаковой проверкой: типы 0 и 1 идут по умолчанию, 2 и 3 используют один обработчик, 4 другой. Последняя запись таблицы для 5 недостижима через эту проверку.

~~~text
0 0x40086104 getnstimeofday
1 0x40086114 getnstimeofday
2 0x40086124 alarm_get_elapsed_realtime
3 0x40086134 alarm_get_elapsed_realtime
4 0x40086144 ktime_get_ts
~~~

**RTCTM2.** Типы 0/1 получают системное время, 2/3 — прошедшее время с одной поправкой очереди 3, 4 — монотонное время ktime_get_ts. На C068C2B8–C4 результат для 2/3 перекладывается из пары (нс, с) в (с, нс). C068C2F8–304 копирует 8 байт с sp+28h. Успех даёт 0, отказ проверки адреса или ненулевой остаток копирования — −14. В этой ветви нет прямого обращения к HYM8563.

**RTCTM3.** Совпадение источника времени не означает одинакового поведения при сне: [RTCQ](rtc-queues.md) выделяет 0 и 2. Проверены 16 вариантов поля типа по байтам ядра и модели переходов; вызовы из конкретных процессов Android и реальные значения не наблюдались.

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
assert sy[0xc068bc78]=='alarm_ioctl'
base=u(0xc068c328);assert base==0x40086104
assert u(0xc068c28c)==0x979ff105
for tag in range(16):
 cmd=base|(tag<<4);j=(tag-2)&0xffffffff
 if tag>4:target=-22
 else:
  pc=u(0xc068c294+4*j) if j<=3 else 0xc068c2a4
  w=u(pc+4);assert w>>24==235
  target=sy[pc+12+((w&0xffffff)<<2)-((w&0x800000)<<3)]
 assert target==(['getnstimeofday']*2+['alarm_get_elapsed_realtime']*2+['ktime_get_ts']+[-22]*11)[tag]
 print(tag,hex(cmd),target)
for l,h in [(0xc068bc78,0xc068bca4),(0xc068bdf8,0xc068be00),(0xc068c284,0xc068c294),(0xc068c2a4,0xc068c320)]:
 for i in c.Cs(c.CS_ARCH_ARM,0).disasm(k[l-v:h-v],l):
  t=i.op_str;print(hex(i.address),i.mnemonic,sy.get(int(t[1:],16),t) if t.startswith('#0x') else t)
PY
~~~
