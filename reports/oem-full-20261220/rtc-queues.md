# Выбор очереди перед установкой RTC

OEM v1.0, VA A32 ядра, локальные Evidence IDs. Уточнение [RTCT](rtc-suspend-threshold.md): проверка близкого срока не безусловна.

**RTCQ1.** В alarm_suspend база A=C11BD828, B=A+D0h=C11BD8F8. C068AE30 ставит байт A+258h в 1. Далее hrtimer_cancel получает A+8 и A+1A8h (не B+8). На C068AE80–98 признаками наличия кандидатов служат слова A+4 и B+4. Когда оба нулевые, C068AED0 → C068B0D8 возвращает 0 без чтения и установки RTC на этом пути. Это не команда отключить ранее установленный будильник и не подтверждение сна.

**RTCQ2.** При одном кандидате берётся он. Для двух C068AEA4–C8 сравнивает сначала +1Ch как знаковое слово (BGT), затем при равенстве +18h как беззнаковое (BHI). Выбирается меньшая пара, при точном равенстве A. Ветка B C068B0E4 загружает B и возвращается на C068AED4.

**RTCQ3.** После выбора следуют rtc_read_time, rtc_tm_to_time и save_time_delta. На C068AF44–50 только +1Ch выбранной очереди передаётся как секунды в rtc_time_to_tm. Младшее поле участвует в выборе, но на этом участке не округляет секунды вверх. Далее действует RTCT. Модель сравнения проверяет 441 пару входов, включая отсутствие, совпадение и крайние машинные значения; это не наблюдение состояния очередей на устройстве. Имена источников очередей по одному смещению не присваиваются.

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
assert u(0xc068b0f4)==0xc11bd828 and u(0xc068b104)==0xc11bd8f8
for l,h in [(0xc068ae24,0xc068af54),(0xc068b0d8,0xc068b0ec)]:
 for i in c.Cs(c.CS_ARCH_ARM,0).disasm(k[l-v:h-v],l):
  t=i.op_str;print(hex(i.address),i.mnemonic,sy.get(int(t[1:],16),t) if t.startswith('#0x') else t)
from itertools import product
cases=[None]+list(product([-2**31,-1,0,1,2**31-1],[0,1,999999999,0xffffffff]))
def pick(a,b):
 if b is None:return None if a is None else 0
 if a is None:return 1
 if a[0]>b[0]:return 1
 if a[0]!=b[0]:return 0
 return int(a[1]>b[1])
for a,b in product(cases,repeat=2):
 opts=[(t,i) for i,t in enumerate((a,b)) if t is not None]
 assert pick(a,b)==(min(opts)[1] if opts else None)
print(len(cases)**2)
PY
~~~
