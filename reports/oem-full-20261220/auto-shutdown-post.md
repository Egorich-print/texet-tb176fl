# Отложенная команда автовыключения после запроса сна

OEM v1.0, локальные Evidence IDs. Адреса hex в classes.dex services.jar; SHA-256 в проверке. Продолжение [ASS2](auto-shutdown-senders.md).

**ASP1.** В конструкторе 79222–7922C PowerManagerService$7 сохраняется в runnableSendGoToBroadcast. goToSleep на 7BAB8–7BABA передаёт reason=2 в goToSleepWithReason. Это не команда отмены из [ASR2](auto-shutdown-receiver.md). После проверки DEVICE_POWER под монитором mLocks ставится isSendSleepBroadcast=true и вызывается goToStandbyLocked (7BAEA–7BAF0). При обычном возврате монитор отпускается и на 7BAF8–7BB06 вызывается mHandler.post(runnableSendGoToBroadcast) без проверки boolean. При исключении путь через 7BB08–7BB0C повторно бросает исключение, не вызывает post.

**ASP2.** На 798C0–798C8 cmp-long сравнивает mLastEventTime с аргументом времени. Строго больше → 7994C return-void. При равенстве или более новом запросе обновляется mLastEventTime, обнуляется mWakeLockState, у распознанных экранных блокировок снимается activated. Далее mStillNeedSleepNotification=true, mUserState=0, setPowerState(0,reason), resetIdle(false), cancelAlarms. Для последнего события 100 запрос 99 обходит эту работу, 100 и 101 проходят. Все три при нормальном возврате ведут к попытке post. На раннем выходе здесь нет сброса isSendSleepBroadcast; при достижении 7A07E с true прямая отправка в setPowerState обходится.

**ASP3.** При исполнении run на 78114–7814E команда GOTOSLEEP=1 отправляется с mUSBConnectState, прочитанным на 78138, а не сохранённым на момент post. Сам run не перепроверяет время запроса или выключение экрана. Следовательно, запрос сообщения не подтверждает переход в standby. Не доказаны возникновение устаревшего запроса в работе, успешная постановка в Handler, доставка, установка будильника или отключение питания.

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
  if c and m.startswith('PowerManagerService'):
   for x,o,r,t in d.ins(c):
    if any(l<=x<=h for l,h in [(0x78114,0x78154),(0x79222,0x7922c),(0x798a8,0x7994c),(0x7a066,0x7a0ba),(0x7bab8,0x7bb0c)]) or 'runnableSendGoToBroadcast' in t:print(m,hex(x),r,t)
 if path=='framework/services.jar':
  assert sha(b)=='ece832fbd2db0864ff0078b2609aac4ba6e3a70d46da8568bd51263200f75bfd'
  assert struct.unpack_from('<4H',d.d,0x798c4)==(0x431,0x804,0x43c,0x42)
  assert 0x798c8+2*0x42==0x7994c and d.d[0x7994c]==d.d[0x7bb06]==14
  for event in (99,100,101):print(event,'skip' if 100>event else 'process','post after normal return')
PY
~~~
