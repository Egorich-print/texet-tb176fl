# Обновление очередей при подготовке ко сну

OEM v1.0, VA ядра A32. Локальные Evidence IDs. Продолжение [RTCIX](rtc-timer-index.md) и [RTCT](rtc-suspend-threshold.md).

**RTCG1.** В update_timer_locked C068AAEC база A=C11BD828. Особые очереди Q=A и A+D0h (0 и 2). Ненулевой байт Q+58h даёт ранний выход до операций с блокировкой и таймером. При нулевом байте для особых очередей, если A+258h равен 0 и второй аргумент ненулевой, C068AB68 вызывает wake_unlock(A+208h) ещё до проверки Q+4. Нулевая голова Q+4 завершает работу.

**RTCG2.** При наличии головы C068ABB0–ABC4 для 0 и 2 повторно проверяется A+258h. При ненулевом значении C068ABE0–ABF0 передаёт управление wake_lock_timeout(C11BDA30,100) и не доходит до hrtimer_try_to_cancel или hrtimer_start_range_ns. Для остальных очередей либо при сброшенном флаге C068ABF4–ACC8 запрашивает отмену Q+8 и новый запуск; результат попытки отмены не проверяется. Пропуск перезапуска не означает остановку ранее запущенного таймера.

**RTCG3.** Объект совпадает с A+208h в alarm_suspend C068B06C–78 при близком сроке (200 тиков). После сброса A+258h там вызывается update_timer_locked с аргументом 0, поэтому эти вызовы не снимают блокировку на C068AB68. Два срока нельзя складывать. Почему ранее отменяются именно таймеры 0 и 4, эта функция не объясняет. Модель ниже проверяет 80 комбинаций при стабильных флагах, без моделирования гонок и фактического сна.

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
A=u(0xc068acd4);assert A==u(0xc041ae64)==u(0xc068b0f4)==0xc11bd828
assert u(0xc068acec)==A+0x208
print(hex(A+0x208),k[u(0xc041ae70)-v:][:64].split(bytes(1))[0])
for l,h in [(0xc041ae1c,0xc041ae2c),(0xc068aaec,0xc068acd4),(0xc068b01c,0xc068b094)]:
 for i in c.Cs(c.CS_ARCH_ARM,0).disasm(k[l-v:h-v],l):
  t=i.op_str;print(hex(i.address),i.mnemonic,sy.get(int(t[1:],16),t) if t.startswith('#0x') else t)
from itertools import product
from collections import Counter
counts=Counter()
for j in range(5):
 for hold,sleep,flag,head in product(range(2),repeat=4):
  special=A+104*j in (A,A+0xd0)
  unlock=not hold and special and not sleep and flag
  action='skip' if hold or not head else 'timeout' if special and sleep else 'start'
  assert (action=='timeout')==bool(j in (0,2) and sleep and head and not hold)
  counts[action,bool(unlock)]+=1
print(counts);assert sum(counts.values())==80
PY
~~~

~~~text
0xc11bda30 b'alarm_rtc'
Counter({('skip', False): 58, ('start', False): 14, ('timeout', False): 4, ('skip', True): 2, ('start', True): 2})
~~~
