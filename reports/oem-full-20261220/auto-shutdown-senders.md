# Автовыключение: batteryState — статус батареи, не тип подключения

OEM v1.0, Evidence IDs локальные. Байтовые смещения hex в classes.dex. SHA-256 framework.jar 4269b0ce9282f32b786caa50fac15e506d47621e5fdf4f355b83cd011b14fde5, services.jar ece832fbd2db0864ff0078b2609aac4ba6e3a70d46da8568bd51263200f75bfd. Продолжение [ASR1–3](auto-shutdown-receiver.md).

**ASS1.** В services.jar BatteryService.sendIntent передаёт status из mBatteryStatus (3B868–3B870), отдельно plugged из mPlugType (3B8B8–3B8C0). На BATTERY_CHANGED PowerManagerService$BatteryReceiver.onReceive читает status с резервом 3 и сохраняет в статический mUSBConnectState (78338–7835E). Исходное значение 0 (790DC–790DE). В framework.jar константы BatteryManager.STATUS с префиксом BATTERY_: CHARGING=2, DISCHARGING=3, FULL=5. BATTERY_PLUGGED_USB тоже 2, но это другое поле.

**ASS2.** GOTOSLEEP=1 (790E6–790E8). В достигнутой ветви setPowerState 7A066–7A0B6 отправка требует oldScreenOn≠newScreenOn, newScreenOn=false и isSendSleepBroadcast=false. В goToSleepWithReason 7BAEA–7BAF0 флаг ставится в true перед goToStandbyLocked. Отдельно PowerManagerService$7.run 78114–7814E отправляет команду через access$4700 (79668). Обе отправки передают batteryState из mUSBConnectState. Условия запуска Runnable здесь не восстановлены.

**ASS3.** NotificationManagerService$2.onReceive 5C71E–5C7CE на SCREEN_ON при false из access$1500 (5D204 mScreenOn) отправляет команду 2 без batteryState. По ASR2 это отмена. Для команды 1 при положительной задержке статус 2 означает отмену, 5 сам по себе допускает постановку. Это проверка сохранённого статуса в момент формирования сообщения, а не наблюдение кабеля. Не доказаны немедленная отмена уже идущего таймера при смене статуса, фактическая доставка или выключение.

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
 if path=='framework/framework.jar':
  vals={}
  for p in d.seq(96,32):
   if d.T[d.u(p)]!='Landroid/os/BatteryManager;':continue
   q=d.u(p+24);n,v=d.leb(d.u(p+28))
   for _ in range(4):_,q=d.leb(q)
   f=0
   for _ in range(n):
    delta,q=d.leb(q);f+=delta;_,q=d.leb(q);tag=d.d[v];v+=1;size=0 if tag&31 in (30,31) else 1+(tag>>5)
    if tag&31==4:
     vals[d.F[f]]=int.from_bytes(d.d[v:v+size],'little');print(d.F[f],hex(v-1),vals[d.F[f]])
    v+=size
  assert [vals['BatteryManager.BATTERY_'+w] for w in ('STATUS_CHARGING','STATUS_DISCHARGING','STATUS_FULL','PLUGGED_USB')]==[2,3,5,2]
  continue
 for i,c in d.D.items():
  m=d.M[i]
  if c and m.startswith(('PowerManagerService','NotificationManagerService','BatteryService.sendIntent:')):
   for x,o,r,t in d.ins(c):
    if any(l<=x<=h for l,h in [(0x3b830,0x3b8c6),(0x5c71e,0x5c7d6),(0x78114,0x78154),(0x78338,0x7835e),(0x790dc,0x790e8),(0x7a066,0x7a0ba),(0x7baea,0x7baf0)]) or x in (0x5d204,0x79668) or 'mUSBConnectState' in t:print(m,hex(x),r,t)
PY
~~~
