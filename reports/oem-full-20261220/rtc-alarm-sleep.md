# RTC при сне и пробуждении: чтение и установка — разные пути

OEM v1.0, VA ядра A32. Локальные Evidence IDs. Продолжение [RTCA](rtc-alarm.md).

**RTCS1.** В probe C07A5028–5030 передаёт rtc_device_register таблицу C07E8A98. Поля +14h и +18h указывают соответственно на hym8563_rtc_read_alarm и hym8563_rtc_set_alarm. В rtc_set_alarm C0689528 проверяется дата, затем после захвата блокировки и проверок вызывается +18h на C0689570, без предварительного rtc_read_alarm.

**RTCS2.** В alarm_suspend два места вызова rtc_set_alarm, в alarm_resume одно. Это число мест, не число операций за один цикл. На C068AD28–48 при возобновлении обнуляются 40 байт, rtc_time_to_tm(0, sp+4) формирует дату начала эпохи, enabled=0. Передаётся запрос отключения будильника, а не установки системных часов на 1970 год. Если он проходит проверки и текущий год не 1970, у HYM8563 выбирается календарная ветвь с записью 0 в 01h. Прямых переходов на rtc_read_alarm из alarm_suspend/resume и rtc_suspend/resume не найдено.

**RTCS3.** На пути чтения после успешного rtc_read_time и захвата блокировки C0689814–981C обнуляет 40 байт результата. На C0689830 вызывается +14h. HYM8563 использует локальный буфер, запрашивает запись нуля в 01h, не заполняет результат и возвращает 0. Поэтому на C0689848–9850 enabled остаётся 0 и выход C0689A14 возвращает 0 без проверки календаря. Это не доказательство исходно выключенного будильника. Среди вызывающих есть rtc_proc_show и rtc_sysfs_show_wakealarm; обращение к ним не следует считать гарантированно пассивным. Исполнение, доступность интерфейсов и успех I²C не установлены.

Прямые A32 B/BL в образе, привязка к ближайшему предшествующему символу; косвенные вызовы в список не входят:

~~~text
0xc0689d70 rtc_dev_ioctl rtc_read_alarm
0xc068a070 rtc_dev_ioctl rtc_set_alarm
0xc068a08c rtc_dev_ioctl rtc_read_alarm
0xc068a3e0 rtc_proc_show rtc_read_alarm
0xc068a778 rtc_sysfs_show_wakealarm rtc_read_alarm
0xc068a83c rtc_sysfs_set_wakealarm rtc_read_alarm
0xc068a878 rtc_sysfs_set_wakealarm rtc_set_alarm
0xc068aad4 alarm_shutdown rtc_set_alarm
0xc068ad48 alarm_resume rtc_set_alarm
0xc068afa8 alarm_suspend rtc_set_alarm
0xc068b048 alarm_suspend rtc_set_alarm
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
import bisect
A=sorted(sy);targets={x:n for x,n in sy.items() if n in ('rtc_read_alarm','rtc_set_alarm','hym8563_rtc_read_alarm')}
assert u(0xc07a52e8)==0xc07e8a98
assert [sy[u(0xc07e8a98+j)] for j in (20,24)]==['hym8563_rtc_read_alarm','hym8563_rtc_set_alarm']
for j,(w,) in enumerate(struct.iter_unpack('<I',k)):
 if (w>>25)&7!=5 or w>>28==15:continue
 x=v+4*j;L=x+8+((w&0xffffff)<<2)-((w&0x800000)<<3)
 if L in targets:print(hex(x),sy[A[bisect.bisect_right(A,x)-1]],targets[L])
for l,h in [(0xc07a501c,0xc07a5034),(0xc0689518,0xc0689588),(0xc0689790,0xc0689854),(0xc0689a14,0xc0689a20),(0xc068c5bc,0xc068c61c),(0xc068ad1c,0xc068ad50)]:
 for i in c.Cs(c.CS_ARCH_ARM,0).disasm(k[l-v:h-v],l):
  t=i.op_str;print(hex(i.address),i.mnemonic,sy.get(int(t[1:],16),t) if t.startswith('#0x') else t)
PY
~~~
