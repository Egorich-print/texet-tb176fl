# SoftAP — имя интерфейса и выход WifiService при исключении

**WIF1.** В framework.jar конструктор WifiStateTracker запрашивает wifi.interface с резервом tiwlan0 и сохраняет mInterfaceName. В заводском build.prop указано wlan0. В services.jar на 8B544–8B550 вызывается startAccessPoint с регистрами v3,v13,v4,v5: получатель, конфигурация, результат getInterfaceName и литерал wl0.1. У NetworkManagementService.startAccessPoint 11 регистров и 4 входа (v7…v10). На 5BB8E к softap stop добавляется v9, то есть результат getInterfaceName, не wl0.1. При штатном свойстве получается **softap stop wlan0**. Значение свойства на устройстве не считывалось.

**WIF2.** В WifiService.setWifiApEnabledBlocking участок [8B53C,8B556) включает вызов на 8B550. Дескриптор catch 01 A0 07 C0 01: тип 928, адрес 192 кодовые единицы от 8B3EC. На 8B56C обработчик [исключения](wifi-softap-result.md) журналирует Exception in startAccessPoint(), передаёт состояние 4 и DRIVER_UNLOAD в setWifiApEnabledState, затем при нормальном возврате этого метода возвращает false через 8B588 → 8B430. Повторного startAccessPoint в этой ветви нет. Передача DRIVER_UNLOAD не доказывает успешной выгрузки драйвера. Повторы извне не исключены.

**Граница.** Это привязка [условного отказа STOP](wifi-softap-order.md) к параметрам Android, не наблюдение работы точки доступа. Смещения — байты раздельных classes.dex. Ни один JAR не исполняется.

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
prop=fs.read(fs.inode(fs.lookup('build.prop')));print([x for x in prop.splitlines() if x.startswith(b'wifi.interface=')])
for name in ['framework','services']:
 jar=Path('scratch/oem-full-20261220/'+name+'.jar');assert jar.read_bytes()==fs.read(fs.inode(fs.lookup('framework/'+name+'.jar')));print(name,sha(jar.read_bytes()))
 sys.modules.pop('d',None)
 with patch.object(Path,'glob',return_value=[jar]):import d
 for idx,code in d.D.items():
  if not code or not d.M[idx].startswith(('WifiStateTracker.<init>:','WifiStateTracker.getInterfaceName:','NetworkManagementService.startAccessPoint:','WifiService.setWifiApEnabledBlocking:')):continue
  for x,o,r,t in d.ins(code):
   if any(lo<=x<=hi for lo,hi in [(0x2305a0,0x2305b0),(0x23146c,0x231470),(0x5bb82,0x5bbac),(0x8b3ec,0x8b3f2),(0x8b430,0x8b430),(0x8b53c,0x8b58a)]):print(hex(x),r,t)
B=zipfile.ZipFile(jar).read('classes.dex');u=lambda x:struct.unpack_from('<I',B,x)[0]
assert struct.unpack_from('<HH',B,0x5bb34)==(11,4)
assert struct.unpack_from('<IHH',B,0x8b5f8)==(168,13,9)
assert B[0x8b611:0x8b616].hex()=='01a007c001'
q=u(u(60)+4*u(u(68)+4*928));print(B[q+1:B.index(bytes(1),q)],hex(0x8b3ec+192*2))
PY
~~~

~~~text
[b'wifi.interface=wlan0']
framework 4269b0ce9282f32b786caa50fac15e506d47621e5fdf4f355b83cd011b14fde5
0x2305a0 001a fe08 'wifi.interface'
0x2305a4 011a f647 'tiwlan0'
0x2305a8 2071 4729 0010 SystemProperties.get:LLL
0x2305ae 000c 
0x2305b0 905b 29c4 iput WifiStateTracker.mInterfaceName
0x23146c 1054 29c4 iget WifiStateTracker.mInterfaceName
0x231470 0011 
services ece832fbd2db0864ff0078b2609aac4ba6e3a70d46da8568bd51263200f75bfd
0x5bb82 041a 341f 'softap stop '
0x5bb86 206e 17db 0043 StringBuilder.append:LL
0x5bb8c 030c 
0x5bb8e 206e 17db 0093 StringBuilder.append:LL
0x5bb94 030c 
0x5bb96 106e 17e1 0003 StringBuilder.toString:L
0x5bb9c 030c 
0x5bb9e 0412 v4=0
0x5bba0 4423 0432 Object
0x5bba4 2071 17b1 0043 String.format:LLL
0x5bbaa 030c 
0x5bbac 206e 0adf 0032 NativeDaemonConnector.doCommand:LL
0x8b3ec 3412 v4=3
0x8b3ee 1912 v9=1
0x8b3f0 4712 v7=4
0x8b3f2 0612 v6=0
0x8b430 030f 
0x8b53c a354 099a iget WifiService.nwService
0x8b540 a454 0998 iget WifiService.mWifiStateTracker
0x8b544 106e 02e9 0004 WifiStateTracker.getInterfaceName:L
0x8b54a 040c 
0x8b54c 051a 3828 'wl0.1'
0x8b550 4072 037a 54d3 INetworkManagementService.startAccessPoint:VLLL
0x8b556 206e 1059 00da WifiService.setWifiApConfiguration:VL
0x8b55c 0362 095a sget WifiService$DriverAction.NO_DRIVER_UNLOAD
0x8b560 4070 105c 3c2a WifiService.setWifiApEnabledState:VIIL
0x8b566 9301 
0x8b568 0029 ff64 goto 8b430
0x8b56c 030d 
0x8b56e 3007 
0x8b570 031a 159f 'WifiService'
0x8b574 031a 08a8 'Exception in startAccessPoint()'
0x8b578 2071 0455 0038 Slog.e:ILL
0x8b57e 0362 0959 sget WifiService$DriverAction.DRIVER_UNLOAD
0x8b582 4070 105c 3c7a WifiService.setWifiApEnabledState:VIIL
0x8b588 6301 
0x8b58a 0029 ff53 goto 8b430
b'Ljava/lang/Exception;' 0x8b56c
~~~
