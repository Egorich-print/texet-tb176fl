# HYM8563: резервная дата и архивная загрузка

OEM v1.0, VA A32 ядра, локальные Evidence IDs. Продолжение [RTCI](rtc-irq.md).

**RTCD1.** В hym8563_probe C07A4FA0–4FE0 структура с sp+0Ch обнуляется на 36 Б, затем tm_mon=11, tm_hour=11, tm_mday=1, tm_year=1+111=112, tm_wday=6. Это 2012-12-01 11:00:00, суббота. В hym8563_set_time C068C45C для такого года вычитается 100, месяц увеличивается на 1. Модель семи байтов BCD от регистра 02h: 00 00 11 01 06 12 12. Это аргументы записи, не измерение I²C.

**RTCD2.** На C07A5170 читается байт регистра 02h. Знаковая загрузка и bge пропускают установку при сброшенном бите 7. Иначе printk и C07A51A0 set_time с резервной структурой. Далее в обоих случаях read_datetime в отдельную структуру, повторное чтение регистра 02h и bcd2bin(byte & 80h). Ненулевой ответ ведёт к C07A51EC set_time. При нуле C07A52A0–52E0 проверяет tm_mon == −1, беззнаковое (tm_year−70)>67 и ненулевой ответ rtc_valid_tm; любое из этих условий также ведёт к повторной точке установки. Годовой фильтр отдельно допускает 1970–2037 включительно. Успех двух чтений регистра и обеих установок здесь не проверяется. Вызовов установки в этих ветвях может быть от нуля до двух.

**RTCD3.** research/boot/live/factory-boot-20261109.txt:218 содержит 2012-12-07 13:00:25 UTC (1354885225), на 525625 секунд позже резерва при одинаковой трактовке UTC. Значение не совпадает с немедленной установкой резерва на этом старте (метка строки 4,114394 с). Само по себе оно не доказывает предшествующий сброс, точность хода, исправность резервного питания или источник исходной даты.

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
for l,h in [(0xc07a4f94,0xc07a4fe4),(0xc07a5160,0xc07a51f0),(0xc07a52a0,0xc07a52e4),(0xc068c45c,0xc068c5a0)]:
 for i in c.Cs(c.CS_ARCH_ARM,0).disasm(k[l-v:h-v],l):
  t=i.op_str;print(hex(i.address),i.mnemonic,sy.get(int(t[1:],16),t) if t.startswith('#0x') else t)
from datetime import datetime,timezone
assert u(0xc07a4fbc)==0xe3a0200b and u(0xc07a4fd4)==0xe282206f
fallback=datetime(2012,12,1,11,tzinfo=timezone.utc)
assert fallback.isoweekday()==6
print(bytes(int(str(x),16) for x in (0,0,11,1,6,12,12)).hex())
print(1354885225-int(fallback.timestamp()))
assert [y for y in range(256) if ((y-70)&0xffffffff)<=67]==list(range(70,138))
PY
~~~
