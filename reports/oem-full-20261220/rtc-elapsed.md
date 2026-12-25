# Прошедшее время при переводе системных часов

OEM v1.0, VA A32 ядра, локальные Evidence IDs. Продолжение [RTCW](rtc-wall-time.md).

**RTCE1.** alarm_get_elapsed_realtime C068B594 использует очередь 3: при базе A=C11BD828 её начало Q=A+138h. При нулевом байте A+190h (Q+58h) вызывается ktime_get_real на C068B5DC. Иначе C068B5C8–D8 копирует пару A+198h (Q+60h), сохранённую при переводе часов. В обоих случаях C068B5E0–614 вычитает поправку A+188h (Q+50h). При заёме секунды к наносекундам прибавляется миллиард. Прямого чтения HYM8563 в этой функции нет.

**RTCE2.** Пусть W — прежнее системное время, O — прежняя поправка, D — величина перевода. После успешного изменения и снятия флага, без учёта времени исполнения, результат (W+D)−(O+D)=W−O. Это компенсация перевода, а не утверждение о точности часов.

**RTCE3.** Между обновлением поправки и снятием флага при таком снимке данных вычисляется W−(O+D). Например, при W=10000 с, O=1000 с и D=+3600 с получаются 9000 → 5400 → 9000 с. Это условная модель, не наблюдение промежуточного чтения. Не установлено, может ли вызывающий код попасть в такое окно. При неудаче do_settimeofday и сохранении старого W тот же сдвиг возможен после очистки флага, если поправка не восстановлена другим путём. Модель проверяет 864 сочетания нормализованных пар без переполнения, не расписание потоков.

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
A=u(0xc068b658);assert A==u(0xc068b920)==0xc11bd828
assert sy[0xc068b594]=='alarm_get_elapsed_realtime'
assert [3*104+j for j in (80,88,96)]==[0x188,0x190,0x198]
for l,h in [(0xc068b594,0xc068b658),(0xc068b700,0xc068b7c0),(0xc068b7f8,0xc068b848)]:
 for i in c.Cs(c.CS_ARCH_ARM,0).disasm(k[l-v:h-v],l):
  t=i.op_str;print(hex(i.address),i.mnemonic,sy.get(int(t[1:],16),t) if t.startswith('#0x') else t)
from itertools import product
B=10**9
def elapsed(w,o):
 s,n=divmod(w,B);t,m=divmod(o,B)
 return (s-t-int(n<m))*B+n-m+(B if n<m else 0)
count=0
for x,y,z in product((-10,0,10),(-10,0,10),(-10,10)):
 for a,b,c in product((0,1,B-1),(0,1,B//2,B-1),(0,1,B//2,B-1)):
  old=x*B+a;new=y*B+b;off=z*B+c;delta=new-old
  before=elapsed(old,off);during=elapsed(old,off+delta);after=elapsed(new,off+delta)
  assert before==old-off==after and during==before-delta
  count+=1
print(count)
PY
~~~
