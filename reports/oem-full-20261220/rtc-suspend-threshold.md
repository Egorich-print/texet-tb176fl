# Порог отказа от сна при близком будильнике

OEM v1.0, VA A32 ядра, локальные Evidence IDs. Продолжение [RTCS](rtc-alarm-sleep.md). Только участок alarm_suspend, уже дошедший до программирования RTC.

**RTCT1.** C068AF44 берёт целевое слово T в r4, C068AF50 преобразует его в календарь, C068AFA0 ставит enabled=1 в sp+10h. После rtc_set_alarm на C068AFA8 заново читает время RTC (C068AFB4), не сам будильник. C068AFC0 rtc_tm_to_time формирует N по sp+6Ch. На этом участке результаты трёх вызовов не проверяются; интерпретация N как текущих секунд предполагает успешное чтение и преобразование.

**RTCT2.** C068AFF0–FC: беззнаковое ((N+1) mod 2³²) < T ведёт на C068B0D8, возврат 0. Для обычных значений это минимум две целые секунды разницы. Иначе при диагностическом бите 10h печатается «alarm about to go off», а независимо от печати C068B018–48 обнуляет структуру, задаёт дату эпохи и enabled=0 и вызывает rtc_set_alarm повторно. Это запрос отключения, не повторная попытка взведения. Модель ниже показывает N, T, возврат; проверено 15 обычных и два случая переполнения.

**RTCT3.** После второго вызова по базе C11BD828 обнуляется байт +258h, wake_lock_timeout получает объект +208h и 200 тиков (C068B06C–78). Затем update_timer_locked для базы и базы+ D0h с аргументом 0. C068B0D0 возвращает −16 (EBUSY). Значение 0 на противоположном пути не подтверждает сон или программирование часов; −16 не доказывает физическое отключение будильника. Не измерялись интервалы или фактические переходы питания.

~~~text
100 99 -16
100 100 -16
100 101 -16
100 102 0
100 103 0
~~~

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
assert sy[0xc068addc]=='alarm_suspend'
assert u(0xc068aff4)==0xe2833001 and u(0xc068aff8)==0xe1530004 and u(0xc068affc)==0x3a000035
assert u(0xc068b0d0)==0xe3e0000f
for i in c.Cs(c.CS_ARCH_ARM,0).disasm(k[0x282f44:0x2830e4],0xc068af44):
 t=i.op_str;print(hex(i.address),i.mnemonic,sy.get(int(t[1:],16),t) if t.startswith('#0x') else t)
def result(now,target):return 0 if ((now+1)&0xffffffff)<target else -16
for now in (100,1354885225,0xfffffffc):
 for delta in (-1,0,1,2,3):
  rc=result(now,now+delta);assert rc==(0 if delta>=2 else -16)
  if now==100:print(now,now+delta,rc)
assert result(0xffffffff,1)==0 and result(0xffffffff,0)==-16
PY
~~~
