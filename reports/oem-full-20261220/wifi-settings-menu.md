# Раздача Wi-Fi в штатном меню

OEM v1.0, локальные Evidence IDs; смещения hex в classes.dex соответствующего архива или в распакованном XML.

**WTM1.** Settings.apk, WirelessSettings.onCreate 33B0C–33B12 загружает 7F04002C. В resources.arsc после пакета 1 идёт пакет 127 (смещение 1053608 десятичное), тип 04, индекс 2C → res/xml/wireless_settings.xml. На 958 узел с ключом tether_settings, на 9B8 intent к TetherSettings.

**WTM2.** На 33CD2–33CE2 вызывается ConnectivityManager.isTetheringSupported. В framework.jar 210E74 результат IConnectivityManager возвращается без инверсии, обработчик 210E7E возвращает false. В services.jar весь ConnectivityService.isTetheringSupported — 3FA90 const/4 v0,0 и 3FA92 return v0. Нет проверки свойств или драйвера. Поэтому при штатном вызове переход 33CEA на 33D0A не выполняется: 33CF6–33D02 ищет и удаляет tether_settings, затем 33D08 return-void. Результат removePreference не проверяется. Проверки списков интерфейсов WirelessSettings далее пропускаются.

**WTM3.** В TetherSettings на 30852–30886 при пустом массиве Wi-Fi удаляются два пункта; даже на этом пути на 308A0 создаётся WifiApEnabler. Наличие класса и [записи wifi_saved_state](wifi-persistence.md) не означает доступность через обычное меню. Проверка WTM2 предшествует [командам netd](wifi-softap-order.md) и не зависит от них. Другие входы в Activity и реальный экран не проверены. Вывод не относится к клиентскому Wi-Fi.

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
 for i,c in d.D.items():
  m=d.M[i]
  if c and m.startswith(('ConnectivityManager.isTetheringSupported:', 'ConnectivityService.isTetheringSupported:', 'WirelessSettings.onCreate:', 'TetherSettings.onCreate:')):
   for x,o,r,t in d.ins(c):
    if 'isTetheringSupported:' in m or 0x33cd2<=x<=0x33d12 or 0x30852<=x<=0x308a6 or x in (0x33b0c,0x33b12):print(hex(x),r,t)
 if path!='app/Settings.apk':continue
 z=zipfile.ZipFile(io.BytesIO(b));a=z.read('resources.arsc');u=lambda i:struct.unpack_from('<I',a,i)[0]
 def string(p,i):
  j=p+u(p+20)+u(p+(u(p)>>16)+4*i)
  if u(p+16)&256:return a[j+2:j+2+a[j+1]].decode()
  return a[j+2:j+2+2*(u(j)&65535)].decode('utf-16le')
 P=1053608;assert u(P+8)==127;q=P+(u(P)>>16);names=[]
 while q<P+u(P+4):
  if u(q)&65535==513 and a[q+8]==4 and u(q+12)>44:
   e=u(q+(u(q)>>16)+44*4)
   if e!=0xffffffff:
    j=q+u(q+16)+e;v=j+(u(j)&65535);assert a[v+3]==3;names.append(string(12,u(v+4)))
  q+=u(q+4)
 print(names);assert names==['res/xml/wireless_settings.xml']
 a=z.read(names[0]);q=8
 while q<len(a):
  if u(q)&65535==258 and q in (0x958,0x9b8):
   print(hex(q),string(8,u(q+20)),[(string(8,u(j+4)),string(8,u(j+16))) for j in range(q+36,q+36+20*(u(q+28)&65535),20) if a[j+15]==3])
  q+=u(q+4)
PY
~~~

~~~text
app/Settings.apk 776c67d1169b7582b56f3c4e6e4671b13ec2e08abaf0fcd61628262d7a56061b
['res/xml/wireless_settings.xml']
0x958 PreferenceScreen [('key', 'tether_settings')]
0x9b8 intent [('targetPackage', 'com.android.settings'), ('action', 'android.intent.action.MAIN'), ('targetClass', 'com.android.settings.TetherSettings')]
framework/framework.jar 4269b0ce9282f32b786caa50fac15e506d47621e5fdf4f355b83cd011b14fde5
framework/services.jar ece832fbd2db0864ff0078b2609aac4ba6e3a70d46da8568bd51263200f75bfd
0x3fa90 0012 v0=0
0x3fa92 000f 
~~~
