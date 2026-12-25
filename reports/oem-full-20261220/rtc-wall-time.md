# Перевод системных часов и очереди будильников

OEM v1.0, VA A32 ядра, локальные Evidence IDs. Продолжение [RTCG](rtc-timer-gate.md) и [RTCIX](rtc-timer-index.md).

**RTCW1.** alarm_set_rtc C068B65C сохраняет входные секунды и наносекунды, готовит календарное время. C068B6FC берёт alarm_rtc, C068B704 читает прежнее системное время. Для Q=A+104i, A=C11BD828, i=0…3, C068B71C–750 пытается отменить hrtimer Q+8, ставит Q+58h=1 и сохраняет старое время по Q+60h (нс, затем с). Результат попытки отмены не проверяется. Флаг блокирует обычное обновление в update_timer_locked. Очередь 4 вне цикла.

**RTCW2.** C068B754–76C нормализует старое минус запрошенное время. C068B770–7BC вычитает эту разность из поправки очереди 3 (A+188h) и копирует результат в очередь 2 (A+120h). Обе получают прежнюю поправку **третьего индекса** плюс изменение системного времени. Это не две независимые прибавки. В нормализованной паре при заёме секунды SBC уменьшает старшее слово и к младшему добавляется миллиард. Модель ниже проверяет 864 сочетаний без переполнения секунд, не исполнение на устройстве.

**RTCW3.** Только затем C068B7FC вызывает do_settimeofday. До проверки результата C068B82C–844 очищает Q+58h и вызывает update_timer_locked(Q,0) для каждой очереди 0…3. На отрицательном ответе C068B884–8A0 минует запись RTC; локального отката поправок не видно. При неотрицательном ответе и наличии устройства C068B8D0 вызывает rtc_set_time и заменяет статус его результатом. При отсутствии устройства сохраняется статус do_settimeofday. В конце wake_unlock, mutex_unlock и возврат r5. Реальное изменение часов и успех I²C не установлены.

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
A=u(0xc068b920);assert A==0xc11bd828 and u(0xc068b924)==A+4*104
assert u(0xc068b91c)==A+0x208 and sy[0xc068b65c]=='alarm_set_rtc'
assert [104*j+80 for j in (2,3)]==[0x120,0x188]
for i in c.Cs(c.CS_ARCH_ARM,0).disasm(k[0x28365c:0x283910],0xc068b65c):
 t=i.op_str;print(hex(i.address),i.mnemonic,sy.get(int(t[1:],16),t) if t.startswith('#0x') else t)
from itertools import product
B=10**9;count=0
for old,new,off in product((-10,0,10),repeat=3):
 if off==0:continue
 for a,b,c in product((0,1,B-1), (0,1,B//2,B-1),(0,1,B//2,B-1)):
  ds,dn=divmod((old-new)*B+a-b,B)
  sec=off-ds-int(c<dn);ns=c-dn+B*int(c<dn)
  assert (sec,ns)==divmod(off*B+c+(new-old)*B+b-a,B)
  count+=1
print(count)
PY
~~~
