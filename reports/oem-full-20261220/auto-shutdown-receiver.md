# Автовыключение: команда, задержка и отмена

OEM v1.0, services.jar SHA-256 ece832fbd2db0864ff0078b2609aac4ba6e3a70d46da8568bd51263200f75bfd. Адреса hex в classes.dex; локальные Evidence IDs.

**ASR1.** AlarmManagerService создаёт Intent для ShutdownActivity, PendingIntent.getActivity → mAutoShutdownSender (30866–308AC), затем AutoShutdownReceiver (30916–30920). Фильтр 2FE7E–2FE90: broadcast.receive.autoshutdown. В onReceive 30068–3009E читает целое D из com.android.settings / SysSettingPrefsFile / AutoShutdownTime. Резерв −1 из 306C6–306C8, также остаётся при NameNotFoundException (30108–30112). Отдельно 300A0–300B8: extras autoShutdownTime (команда C, **не задержка**) и batteryState (S), оба по умолчанию 0. Строка действия также встречается в NotificationManagerService$2.onReceive 5C78A, PowerManagerService$7.run 78118 и PowerManagerService.setPowerState 7A086. Условия отправки и смысл S на стороне источника здесь не установлены.

**ASR2.** Ветка 300F0–3013E: D≤0 либо S=2 → отмена независимо от C. Иначе C=1 (GOTOSLEEP) → постановка, C=2 (SLEEPTOON) → отмена, прочие команды оставляют таймер без изменения. Поле приёмника mUSBConnectState очищается на 30102. Метод отмены проверяет sender на null и вызывает remove (30014–3003A). S=2 не доказательство конкретного кабеля. Модель 80 сочетаний, не журнал событий.

**ASR3.** ShutDownAlarmStart 2FEB4–2FFEE берёт Calendar.getInstance, поля 11/12/13 (час суток, минута, секунда), делит положительное D на 1000 целочисленно (2FEFE), раскладывает по 60, добавляет с переносами и задаёт поля заново. Поле миллисекунд явно не переписывает. Для D=1…999 прибавка нулевая, но запрос не отменяется. Пример 23:59:59 + 60000 мс → поля 24:00:59 до нормализации Calendar. Модель 40 наборов проверяет арифметику полей, не часовой пояс или переход летнего времени. Результат getTimeInMillis передаётся в [set](rtc-service-set.md) с типом 0 RTC_WAKEUP и mAutoShutdownSender. Это календарный срок, не elapsedRealtime. См. [обработку бита 0](rtc-time-set-event.md). Получение события, запуск Activity и снятие питания не наблюдались.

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
for path in ('framework/framework.jar','framework/services.jar'):
 b=fs.read(fs.inode(fs.lookup(path)));print(path,sha(b));sys.modules.pop('d',None)
 with patch.object(Path,'glob',return_value=[io.BytesIO(b)]):import d
 for i,c in d.D.items():
  m=d.M[i]
  if c and m.startswith(('AlarmManagerService$AutoShutdownReceiver.', 'AlarmManagerService.<','AlarmManagerService.access$', 'PowerManagerService$7.run:', 'PowerManagerService.setPowerState:', 'NotificationManagerService$2.onReceive:')):
   for x,o,r,t in d.ins(c):
    if 0x2fe5c<=x<=0x3013e or 0x306c4<=x<=0x306dc or 0x30866<=x<=0x308ac or 0x30916<=x<=0x30920 or x in (0x30acc,0x30ae4,0x30afc,0x30b2c) or 'broadcast.receive.autoshutdown' in t:print(m,hex(x),r,t)
from collections import Counter
print(Counter('cancel' if delay<=0 or state==2 or action==2 else 'set' if action==1 else 'keep' for delay in (-1,0,1,1000,60000) for state in range(4) for action in range(4)))
N=0
for now in (0,59,3599,43200,86399):
 for delay in (1,999,1000,59999,60000,3600000,86400000,2147483647):
  h,m,s=now//3600,now//60%60,now%60
  q=delay//1000;s+=q%60;m+=q//60%60;h+=q//3600
  if s>=60:s-=60;m+=1
  if m>=60:m-=60;h+=1
  assert h*3600+m*60+s==now+q;N+=1
print(N)
PY
~~~
