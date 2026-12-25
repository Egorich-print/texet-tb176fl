# Пять очередей: какие таймеры отменяются перед сном

OEM v1.0, VA ядра A32, локальные Evidence IDs. Продолжение [RTCQ](rtc-queues.md). Нумерация с нуля.

**RTCIX1.** alarm_driver_init C041ADAC. База A=C11BD828. Для i=0…3 вызов C041ADE0 получает A+8×(13i+1), r1=0, r2=0. Отдельно C041AE04 получает A+1A8h, r1=1, r2=0. Обработчик всех пяти — alarm_timer_triggered C068B108, записан по адресу таймера +20h. Независимая сверка шага: alarm_start_range C068B968–97C вычисляет A+68h×индекс из поля +0Ch объекта запроса.

Индекс, VA очереди, VA hrtimer, аргумент r1 при инициализации:

~~~text
0 0xc11bd828 0xc11bd830 0
1 0xc11bd890 0xc11bd898 0
2 0xc11bd8f8 0xc11bd900 0
3 0xc11bd960 0xc11bd968 0
4 0xc11bd9c8 0xc11bd9d0 1
~~~

**RTCIX2.** C068AE74 и C068AE7C вызывают hrtimer_cancel для A+8 и A+1A8h — индексы 0 и 4. Следом C068AE80–84 читаются A+4 и A+D4h, то есть поля +4 очередей 0 и 2. При выборе второй C068B0E4 загружает A+D0h. update_timer_locked C068AAF0–AB10 также выделяет A и A+D0h. Таймер очереди 2 лежит по A+D8h, а не A+1A8h.

**RTCIX3.** Два вызова отмены не соответствуют попарно двум кандидатам на программирование RTC. Это различие адресов, не доказательство ошибки прошивки, пропуска будильника или того, что таймер 2 остаётся активным. Результаты отмены и фактическое состояние очередей не измерялись.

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
A=u(0xc041ae64);assert A==u(0xc068b0f4)==u(0xc068bacC)==u(0xc068acd4)==0xc11bd828
assert sy[u(0xc041ae68)]=='alarm_timer_triggered'
for j in range(5):
 Q=A+104*j;H=A+8*(13*j+1) if j<4 else A+0x1a8
 assert H==Q+8
 print(j,hex(Q),hex(H),int(j==4))
assert u(0xc068b104)==A+2*104
for l,h in [(0xc041adac,0xc041ae10),(0xc068b968,0xc068b980),(0xc068aaf0,0xc068ab14),(0xc068ae6c,0xc068aed8),(0xc068b0e4,0xc068b0ec)]:
 for i in c.Cs(c.CS_ARCH_ARM,0).disasm(k[l-v:h-v],l):
  t=i.op_str;print(hex(i.address),i.mnemonic,sy.get(int(t[1:],16),t) if t.startswith('#0x') else t)
PY
~~~
