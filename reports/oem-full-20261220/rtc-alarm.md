# HYM8563: выбор таймера и календаря

OEM v1.0, VA ядра A32. Локальные Evidence IDs. Соседние слоты C07E8AAC/B0 указывают на hym8563_rtc_read_alarm и hym8563_rtc_set_alarm. См. также [IRQ103](rtc-irq.md).

**RTCA1.** В set_alarm после чтения текущего времени C068C800 сравниваются год, месяц, день месяца и час (C068C814–850). Различие любого поля ведёт на C068C974. При совпадении сравниваются минуты и секунды: прошедшее либо равное время даёт 0; для будущего вычисляется разность в секундах. Сравнение C068C8A8–B0 строго >255. При 0…255 в 0Eh и 0Fh запрашивается запись 82h и байта разности (C068C900–90C), затем в 01h записывается прочитанное значение OR 1. В этой ветви нет проверки байта enabled. Значение 0 не интерпретируется здесь как гарантированное немедленное срабатывание.

**RTCA2.** На календарной ветви сохраняется 40 Б запроса (данные драйвера +2Ch). C068C9EC–CA68 формирует для 09h…0Ch четыре байта BCD: минуты, час, день месяца, день недели, с очисткой бита 7. Секунды не передаются и прибавления минуты нет. Месяц и год участвуют в ограничении дня через rtc_month_days, но не входят в эти четыре байта. При enabled==1 записывается прочитанный 01h OR 2, иначе 0. Обе ветви сначала запрашивают обнуление 01h и в конце возвращают 0 без проверки успешности I²C. Пример: 12:59:59 → 13:00:00 проходит календарную ветвь, а 12:00:10 → 12:04:25 — таймер 255.

**RTCA3.** read_alarm C068C5BC–618 читает четыре байта с 09h в локальный буфер, затем C068C604–608 запрашивает запись нуля в 01h. Входной указатель на результат не сохраняется и не заполняется, возвращается 0. Нельзя считать этот callback безобидным чтением. Не проверены реальные вызовы из Android, исполнение записей, точность и факт пробуждения. Модель ниже проверяет арифметику 3600² пар внутри одного часа, а не аппаратные часы.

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
assert [sy[u(x)] for x in (0xc07e8aac,0xc07e8ab0)]==['hym8563_rtc_read_alarm','hym8563_rtc_set_alarm']
for l,h in [(0xc068c5bc,0xc068c61c),(0xc068c7d4,0xc068caec)]:
 for i in c.Cs(c.CS_ARCH_ARM,0).disasm(k[l-v:h-v],l):
  t=i.op_str;print(hex(i.address),i.mnemonic,sy.get(int(t[1:],16),t) if t.startswith('#0x') else t)
def mode(now,target):
 if now//3600!=target//3600:return 'calendar'
 m,s=divmod(now,60);M,S=divmod(target,60)
 d=60*(M-m)+S-s if M>m else S-s if M==m and S>s else 0
 return d if d<=255 else 'calendar'
for now in range(3600):
 for target in range(3600):
  assert mode(now,target)==('calendar' if target-now>255 else max(0,target-now))
for pair in [(10,9),(10,10),(10,265),(10,266),(3599,3600)]:print(pair,mode(*pair))
PY
~~~

~~~text
(10, 9) 0
(10, 10) 0
(10, 265) 255
(10, 266) calendar
(3599, 3600) calendar
~~~
