# Раздача USB и Wi-Fi: ответы службы независимо от меню

Локальные Evidence IDs. OEM v1.0, адреса hex — смещения байтов в classes.dex соответствующего архива. Продолжение [WTM](wifi-settings-menu.md).

**TIL1 — шаблоны.** В services.jar ConnectivityService.getTetherableUsbRegexs (3FA38) и getTetherableWifiRegexs (3FA50) выполняют const/4 0 → new-array → return-object. Оба возвращают новый String[0], не null. В framework.jar ConnectivityManager передаёт ответы без изменения (210D84–210D8C, 210DC0–210DC8); на путях обработчиков 210D8E и 210DCA также создаёт пустые массивы. Перечисления реальных интерфейсов здесь нет.

**TIL2 — условный вход в TetherSettings.** Если onCreate доходит до этих запросов, при длине USB 0 переход 30830 не взят, 30840 удаляет mUsbTether. При длине Wi-Fi 0 переход 30864 не взят, 30874 и 30886 удаляют mEnableWifiAp и mWifiApSettings. На 308A0 всё равно конструируется WifiApEnabler. Результаты removePreference не проверяются. Это отдельное условие от скрытия родительского пункта; фактический запуск Activity не проверялся.

**TIL3 — операции.** В services.jar getTetherableIfaces (3FA24), getTetheredIfaces (3FA68), getTetheringErroredIfaces (3FA7C) возвращают null, в отличие от шаблонов. tether (401F4), untether (40208), getLastTetherError (3F98C) без обращения к аргументу возвращают 3. В framework.jar среди 38 записей static_values ConnectivityManager значение TETHER_ERROR_UNSUPPORTED по 64921F — 04 03 (тип int, значение 3). Это не результат опроса оборудования или сохранённая последняя ошибка. Не распространять на отдельный API WifiService.setWifiApEnabled, подключение к точке доступа и USB Mass Storage.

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
for path in ('app/Settings.apk','framework/framework.jar','framework/services.jar'):
 b=fs.read(fs.inode(fs.lookup(path)));print(path,sha(b));sys.modules.pop('d',None)
 with patch.object(Path,'glob',return_value=[io.BytesIO(b)]):import d
 if 'framework.jar' in path:
  found=[]
  for p in d.seq(96,32):
   if d.T[d.u(p)]!='Landroid/net/ConnectivityManager;':continue
   q=d.u(p+24);n,v=d.leb(d.u(p+28));assert n==38
   for _ in range(4):_,q=d.leb(q)
   f=0
   for _ in range(n):
    delta,q=d.leb(q);f+=delta;_,q=d.leb(q);tag=d.d[v];v+=1;size=0 if tag&31 in (30,31) else 1+(tag>>5)
    if d.F[f]=='ConnectivityManager.TETHER_ERROR_UNSUPPORTED':
     found.append((v-1,tag,d.d[v:v+size]));print(d.F[f],hex(v-1),tag,d.d[v:v+size].hex())
    v+=size
  assert found==[(0x64921f,4,bytes([3]))]
 seen=0
 for i,c in d.D.items():
  m=d.M[i]
  if not c or not m.startswith(('ConnectivityService.getTether','ConnectivityManager.getTetherableWifi','ConnectivityManager.getTetherableUsb','ConnectivityService.tether:','ConnectivityService.untether:','ConnectivityService.getLastTetherError:','TetherSettings.onCreate:')):continue
  rows=list(d.ins(c));print(m)
  if m.startswith('ConnectivityService.'):
   seen+=1
   expected=['0012','0023 0433','0011'] if 'Regexs' in m else ['0012','0011'] if 'Ifaces' in m else ['3012','000f']
   assert [r for x,o,r,t in rows]==expected
  for x,o,r,t in rows:
   if not m.startswith('TetherSettings') or 0x3081e<=x<=0x308a0:print(hex(x),r,t)
 if path.endswith('services.jar'):assert seen==8
PY
~~~

~~~text
app/Settings.apk 776c67d1169b7582b56f3c4e6e4671b13ec2e08abaf0fcd61628262d7a56061b
framework/framework.jar 4269b0ce9282f32b786caa50fac15e506d47621e5fdf4f355b83cd011b14fde5
ConnectivityManager.TETHER_ERROR_UNSUPPORTED 0x64921f 4 03
framework/services.jar ece832fbd2db0864ff0078b2609aac4ba6e3a70d46da8568bd51263200f75bfd
ConnectivityService.getLastTetherError:IL
0x3f98c 3012 v0=3
0x3f98e 000f 
ConnectivityService.getTetherableIfaces:L
0x3fa24 0012 v0=0
0x3fa26 0011 
ConnectivityService.getTetherableUsbRegexs:L
0x3fa38 0012 v0=0
0x3fa3a 0023 0433 String
0x3fa3e 0011 
ConnectivityService.getTetherableWifiRegexs:L
0x3fa50 0012 v0=0
0x3fa52 0023 0433 String
0x3fa56 0011 
ConnectivityService.getTetheredIfaces:L
0x3fa68 0012 v0=0
0x3fa6a 0011 
ConnectivityService.getTetheringErroredIfaces:L
0x3fa7c 0012 v0=0
0x3fa7e 0011 
ConnectivityService.tether:IL
0x401f4 3012 v0=3
0x401f6 000f 
ConnectivityService.untether:IL
0x40208 3012 v0=3
0x4020a 000f 
~~~
