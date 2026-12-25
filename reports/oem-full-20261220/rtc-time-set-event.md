# Бит 0x10000: перевод часов и обработка одновременно пришедших таймеров

OEM v1.0, Evidence IDs локальные. Адреса ядра VA ARM, Java — байты classes.dex services.jar (SHA-256 ece832fbd2db0864ff0078b2609aac4ba6e3a70d46da8568bd51263200f75bfd). Продолжение [WAIT](rtc-wait-mask.md).

**RTCTS1.** В alarm_ioctl ветвь с очищенным полем типа и базой 40086105h (C068BDEC–BDF4) после успешного получения аргумента вызывает [alarm_set_rtc](rtc-wall-time.md) на C068C1FC. Результат сохраняется в r4, но до C068C238 нет проверки его знака: в [C11BDA88+114h] добавляется через OR бит 10000h и вызывается __wake_up для C0911140. Это уведомление о прохождении вызова, не подтверждение успешного перевода или записи HYM8563. Не распространять на ранний отказ копирования.

**RTCTS2.** В AlarmThread.run 2FB12–2FB1A проверяется v21 & 10000h. Если бит задан, remove(mTimeTickSender) через access$200 (30B14), затем mClockReceiver.scheduleTimeTickEvent и sendBroadcast для android.intent.action.TIME_SET с добавлением флага 20000000h (2FB32–2FB82). Обе ветви сходятся на 2FB88. При обычном продолжении под mLock читаются currentTimeMillis (v18) и elapsedRealtime (v16).

**RTCTS3.** Четыре независимых теста 2FBAC/2FC0A/2FC40/2FC76 проверяют 1/2/4/8. Через access$600/800/900/1000 выбираются RTC_WAKEUP, RTC, ELAPSED_REALTIME_WAKEUP, ELAPSED_REALTIME, соответственно. access$700 → triggerAlarmsLocked (30BF0) получает для первых двух v18, для вторых v16. Только после обработки первого списка до проверки второго стоит прямой PowerManager.pokeSystem (2FC04), без проверки размера результата. Это не отменяет участия типа 2 в [выборе RTC перед сном](rtc-queues.md). В этом блоке нет пятого теста 10h перед ArrayList.iterator.

Модель для 32 младших масок: добавление 10000h не меняет выбор четырёх списков. Например, 10005h означает ветвь TIME_SET, затем обработку списков 0 и 2 с одним прямым pokeSystem. Это не три подтверждённых события на устройстве. Не проверены доставка broadcast, результат вызова питания и физическое пробуждение.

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
assert u(0xc068c32c)==0x40086105 and u(0xc068c330)==0xc11bda88 and u(0xc068c350)==0xc0911140
for l,h in [(0xc068bdec,0xc068bdf8),(0xc068c19c,0xc068c23c)]:
 for i in c.Cs(c.CS_ARCH_ARM,0).disasm(k[l-v:h-v],l):
  t=i.op_str;print(hex(i.address),i.mnemonic,sy.get(int(t[1:],16),t) if t.startswith('#0x') else t)
for path in ('framework/framework.jar','framework/services.jar'):
 b=fs.read(fs.inode(fs.lookup(path)));print(path,sha(b));sys.modules.pop('d',None)
 with patch.object(Path,'glob',return_value=[io.BytesIO(b)]):import d
 for i,c in d.D.items():
  m=d.M[i]
  if c and m.startswith(('AlarmManagerService$AlarmThread.run:', 'AlarmManagerService.access$')):
   rows=list(d.ins(c))
   if 'AlarmThread.run:' in m:
    assert [x for x,o,r,t in rows if 'pokeSystem' in t]==[0x2fc04]
    bits=[d.d[x+3] for x,o,r,t in rows if x in (0x2fbac,0x2fc0a,0x2fc40,0x2fc76)]
    assert bits==[1,2,4,8]
    for mask in range(32):
     assert [i for i,v in enumerate(bits) if (mask|65536)&v]==[i for i in range(4) if mask>>i&1]
    print('masks',32)
   for x,o,r,t in rows:
    if 0x2fb12<=x<=0x2fcac or ('access$' in m and t):print(hex(x),m,r,t)
PY
~~~
