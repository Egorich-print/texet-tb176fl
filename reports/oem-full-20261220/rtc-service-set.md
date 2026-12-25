# AlarmManagerService: выбор списка и постановка срока

OEM v1.0. Локальные Evidence IDs. Адреса — байтовые смещения hex в classes.dex соответствующего JAR, не VA ядра. SHA-256 services.jar ece832fbd2db0864ff0078b2609aac4ba6e3a70d46da8568bd51263200f75bfd; framework.jar 4269b0ce9282f32b786caa50fac15e506d47621e5fdf4f355b83cd011b14fde5.

**RTCAS1.** В services.jar одноразовый set (31488–31494) вызывает setRepeating с интервалом 0. При null PendingIntent — предупреждение и выход. Иначе под mLock заполняются type, when, repeatInterval, operation; removeLocked предшествует addAlarmLocked. В 315DA–315DE только индекс вставки 0 приводит к setLocked на этом пути. Индекс из Collections.binarySearch с mIncreasingTimeOrder, при отрицательном результате r берут −r−1 (30C38–30C64). Это индекс внутри типа, не среди всех будильников.

getAlarmList (30D08, таблица 30D2C): 0 → mRtcWakeupAlarms, 1 → mRtcAlarms, 2 → mElapsedRealtimeWakeupAlarms, 3 → mElapsedRealtimeAlarms, иначе null. Именно номера 0 и 2 совпадают с [кандидатами ядра при suspend](rtc-queues.md). Это сопоставление номеров, не трасса через JNI; тип 4 здесь не имеет списка.

**RTCAS2.** init → mDescriptor (307FC–30804). При значении не −1 конструктор запускает mWaitThread (30946–30954). В setLocked 30EAA–30EF2 при том же условии вызывается set:VIIJJ (30ED6) с дескриптором, типом и двумя long: для отрицательного when оба нули, иначе секунды when/1000 и наносекунды (when%1000)×1000×1000. Например, 1001 мс → (1,1000000). Модель проверяет семь сроков, не границы нативного time_t.

**RTCAS3.** При −1 конструктор пишет предупреждение (3095C–3096A) вместо запуска потока. В 30EF4–30F18 создаётся Message с what=1, вызываются mHandler.removeMessages(1) и sendMessageAtTime(message, alarm.when) без проверки boolean. Тип здесь не участвует; даже отрицательный срок минует обнуление RTCAS2. В framework.jar Handler передаёт срок в enqueueMessage (12D0FA), MessageQueue.next сравнивает Message.when с SystemClock.uptimeMillis (256EF2–256F18), см. [источники часов](rtc-android-clock.md).

Следствие: при двух последовательных постановках голов разных списков в резервной ветви вторая может снять ещё ожидающее сообщение первой. Это не удаление самого Alarm из списка. Календарный срок передаётся без перевода в uptime; ветвь не равнозначна аппаратному пробуждению. Не установлены реальный отказ открытия, пропуск события, результат нативного set или программирование HYM8563. Ошибка отдельного ioctl не тождественна mDescriptor=−1.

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
  if c and m.startswith(('AlarmManagerService.addAlarmLocked:', 'AlarmManagerService.getAlarmList:', 'AlarmManagerService.<init>:', 'AlarmManagerService.set:', 'AlarmManagerService.setLocked:', 'AlarmManagerService.setRepeating:', 'MessageQueue.next:', 'MessageQueue.enqueueMessage:', 'Handler.sendMessageAtTime:')):
   for x,o,r,t in d.ins(c):
    if '<init>' in m and not (0x307fc<=x<=0x30804 or 0x30946<=x<=0x3096a):continue
    if 'MessageQueue.next' in m and not 0x256ef2<=x<=0x256f18:continue
    if 'MessageQueue.enqueue' in m and 'Message.when' not in t:continue
    print(m,hex(x),r,t)
for w in (-1,0,1,999,1000,1001,1354885225123):
 sec,ms=divmod(max(w,0),1000);ns=ms*1000000
 assert sec*1000+ns//1000000==max(w,0) and 0<=ns<10**9
 print(w,sec,ns)
PY
~~~
