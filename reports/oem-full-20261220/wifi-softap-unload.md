# SoftAP: когда DRIVER_UNLOAD приводит к вызову unloadDriver

**WUA1 — условие.** В services.jar, WifiService.setWifiApEnabledState (code_item 8B61C, 10 регистров, 4 входа), v6 — this, v7 — новое состояние, v9 — действие. На 8B62C текущее mWifiApState сохраняется в v3 для уведомления. На 8B630 то же поле заново читается в v4 для сравнения с 4. При v4 ≠ 4 или v9 ≠ DRIVER_UNLOAD переход сразу на 8B64C. Сравнение не использует новое v7. Два чтения не следует считать атомарным снимком.

**WUA2 — уточнение [WIF2](wifi-softap-interface.md).** На пути включения 8B4C0–8B4C6 сначала устанавливается 2. При [исключении](wifi-softap-result.md) на 8B57E–8B582 передаются 4 и DRIVER_UNLOAD. При сохранении 2 до проверки вызова выгрузки здесь нет. Если при проверке уже 4 и действие DRIVER_UNLOAD, 8B646 вызывает WifiStateTracker.unloadDriver, а следующая инструкция сразу вызывает Binder.clearCallingIdentity без move-result. В framework.jar трекер возвращает boolean WifiNative.unloadDriver. Его false не меняет ход этого метода; исключение не тождественно false.

**WUA3 — уведомление.** При нормальном продолжении на 8B66A записывается v7. В android.net.wifi.WIFI_AP_STATE_CHANGED попадают wifi_state=v7 и previous_wifi_state=v3; 8B69E вызывает sendStickyBroadcast. Для описанного перехода без параллельных изменений это 4 и 2. Не доказаны доставка уведомления, состояние модуля или выгрузка из других мест. Последние четыре строки — модель условия для нового состояния 4, не трасса устройства.

## Повтор по двум JAR, смещения в байтах classes.dex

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
  if not code or not d.M[idx].startswith(('WifiService.setWifiApEnabledState:','WifiStateTracker.unloadDriver:','WifiService.setWifiApEnabledBlocking:')):continue
  print(d.M[idx],hex(code))
  for x,o,r,t in d.ins(code):
   if 'Blocking' not in d.M[idx] or 0x8b4bc<=x<=0x8b4cc or 0x8b57e<=x<=0x8b58a or x==0x8b3f0:print(hex(x),r,t)
B=zipfile.ZipFile(jar).read('classes.dex');h=lambda x:struct.unpack_from('<H',B,x)[0]
assert (h(0x8b61c),h(0x8b61e))==(10,4)
assert [h(x) for x in (0x8b62c,0x8b630,0x8b636,0x8b63e,0x8b64c,0x8b66a)]==[0x6352,0x6452,0x5433,0x4933,0x0071,0x6759]
for old in (2,4):
 for action in (False,True):print('old, DRIVER_UNLOAD, call, new',old,action,old==4 and action,4)
PY
~~~

~~~text
[b'wifi.interface=wlan0']
framework 4269b0ce9282f32b786caa50fac15e506d47621e5fdf4f355b83cd011b14fde5
WifiStateTracker.unloadDriver:Z 0x233ce8
0x233cf8 011d 
0x233cfa 0071 3a3b 0000 WifiNative.unloadDriver:Z
0x233d00 000a 
0x233d02 011e 
0x233d04 000f 
0x233d06 000d 
0x233d08 011e 
0x233d0a 0027 
services ece832fbd2db0864ff0078b2609aac4ba6e3a70d46da8568bd51263200f75bfd
WifiService.setWifiApEnabledBlocking:ZZIL 0x8b3dc
0x8b3f0 4712 v7=4
0x8b4bc 0b38 003e eqz 8b538
0x8b4c0 2312 v3=2
0x8b4c2 0462 095a sget WifiService$DriverAction.NO_DRIVER_UNLOAD
0x8b4c6 4070 105c 4c3a WifiService.setWifiApEnabledState:VIIL
0x8b4cc 0b38 0061 eqz 8b58e
0x8b57e 0362 0959 sget WifiService$DriverAction.DRIVER_UNLOAD
0x8b582 4070 105c 3c7a WifiService.setWifiApEnabledState:VIIL
0x8b588 6301 
0x8b58a 0029 ff53 goto 8b430
WifiService.setWifiApEnabledState:VIIL 0x8b61c
0x8b62c 6352 0995 iget WifiService.mWifiApState
0x8b630 6452 0995 iget WifiService.mWifiApState
0x8b634 4512 v5=4
0x8b636 5433 000b ne 8b64c
0x8b63a 0462 0959 sget WifiService$DriverAction.DRIVER_UNLOAD
0x8b63e 4933 0007 ne 8b64c
0x8b642 6454 0998 iget WifiService.mWifiStateTracker
0x8b646 106e 0310 0004 WifiStateTracker.unloadDriver:Z
0x8b64c 0071 0313 0000 Binder.clearCallingIdentity:J
0x8b652 000b 
0x8b654 3412 v4=3
0x8b656 4733 0028 ne 8b6a6
0x8b65a 6454 097e iget WifiService.mBatteryStats
0x8b65e 1072 0537 0004 IBatteryStats.noteWifiOn:V
0x8b664 2071 0316 0010 Binder.restoreCallingIdentity:VJ
0x8b66a 6759 0995 iput WifiService.mWifiApState
0x8b66e 0222 0063 Intent
0x8b672 041a 1872 'android.net.wifi.WIFI_AP_STATE_CHANGED'
0x8b676 2070 0104 0042 Intent.<init>:VL
0x8b67c 0415 1000 
0x8b680 206e 0107 0042 Intent.addFlags:LI
0x8b686 041a 37fb 'wifi_state'
0x8b68a 306e 0122 0742 Intent.putExtra:LLI
0x8b690 041a 2ead 'previous_wifi_state'
0x8b694 306e 0122 0342 Intent.putExtra:LLI
0x8b69a 6454 0980 iget WifiService.mContext
0x8b69e 206e 00f2 0024 Context.sendStickyBroadcast:VL
0x8b6a4 000e 
0x8b6a6 1412 v4=1
0x8b6a8 4733 ffde ne 8b664
0x8b6ac 6454 097e iget WifiService.mBatteryStats
0x8b6b0 1072 0536 0004 IBatteryStats.noteWifiOff:V
0x8b6b6 d728 goto 8b664
0x8b6b8 040d 
0x8b6ba d528 goto 8b664
0x8b6bc 040d 
0x8b6be 2071 0316 0010 Binder.restoreCallingIdentity:VJ
0x8b6c4 0427 
old, DRIVER_UNLOAD, call, new 2 False False 4
old, DRIVER_UNLOAD, call, new 2 True False 4
old, DRIVER_UNLOAD, call, new 4 False False 4
old, DRIVER_UNLOAD, call, new 4 True True 4
~~~
