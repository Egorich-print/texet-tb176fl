# WifiStateTracker: потеря связи с wpa_supplicant

**WLO1.** В framework.jar после [отказа WifiMonitor](wifi-monitor-retry.md) при доставке Message.what=2 таблица packed-switch 23298C ведёт с 231764 на 231A3C. Адреса — байты classes.dex. Сначала mRunState=4 и updateBatteryWorkSourceLocked(null). Это не запись 4 в mWifiState. Первое AtomicInteger.get по 231A6E при результате 1 пропускает второе чтение и выбирает штатную ветвь. Иначе на 231A92 читается состояние повторно: 0 также ведёт к штатной ветви. Для стабильного 0 или 1 журналируется Connection to supplicant lost, для 2, 3 или 4 — Supplicant died unexpectedly. Если значения меняются, пара (3,1) считается неожиданной, (3,0) — нет.

**WLO2.** Обе ветви закрывают соединение со службой. Только неожиданная вызывает resetConnections(true). Далее при наличии mDhcpTarget вызывается quit его Looper и поле очищается. Удаляется сохранённое уведомление android.net.wifi.STATE_CHANGE. При isSystemReady() отправляется android.net.wifi.supplicant.CONNECTION_CHANGE с connected=false. Устанавливаются DISCONNECTED, UNINITIALIZED и оба флага mHaveIpAddress и mObtainingIpAddress=false.

**WLO3.** На 231BDA штатная ветвь выходит. Неожиданная вызывает WifiManager.setWifiEnabled(false) на 231BEE и не проверяет результат. Это запрос, не доказательство выключения радио. Сообщение о неожиданной потере может следовать и за неудачным первоначальным подключением; само по себе оно не доказывает завершение процесса. Доставка и исполнение на устройстве не наблюдались.

## Повтор по IMG

Последние пять строк — модель: первое чтение и флаг неожиданной потери для вторых значений 0…4. В строке 1 второе чтение отсутствует; значения столбцов условные.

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
for name in ['framework']:
 jar=Path('scratch/oem-full-20261220/'+name+'.jar');assert jar.read_bytes()==fs.read(fs.inode(fs.lookup('framework/'+name+'.jar')));print(name,sha(jar.read_bytes()))
 sys.modules.pop('d',None)
 with patch.object(Path,'glob',return_value=[jar]):import d
 for idx,code in d.D.items():
  if not code or not d.M[idx].startswith('WifiStateTracker.handleMessage:'):continue
  for x,o,r,t in d.ins(code):
   if 0x231758<=x<=0x23176a or 0x231a3c<=x<0x231c2a:print(hex(x),r,t)
B=zipfile.ZipFile(jar).read('classes.dex');print(sha(B))
assert struct.unpack_from('<HHi',B,0x23298c)==(0x100,15,1)
assert 0x231764+2*struct.unpack_from('<i',B,0x232998)[0]==0x231a3c
for a in range(5):
 row=[]
 for b in range(5):
  if a==1:flag=0
  elif b==0:flag=0
  else:flag=1
  assert flag==(a!=1 and b!=0);row.append(flag)
 print(a,row)
PY
~~~

~~~text
[b'wifi.interface=wlan0']
framework 4269b0ce9282f32b786caa50fac15e506d47621e5fdf4f355b83cd011b14fde5
0x231758 0008 001c 
0x23175c 0052 3050 iget Message.what
0x231760 1702 0000 
0x231764 172b 0914 0000 switch 23298c{'0x1': '0x23176c', '0x2': '0x231a3c', '0x3': '0x231c64', '0x4': '0x2321b4', '0x5': '0x232478', '0x6': '0x232656', '0x7': '0x2327be', '0x8': '0x2324c0', '0x9': '0x23176a', '0xa': '0x232510', '0xb': '0x232552', '0xc': '0x232832', '0xd': '0x232928', '0xe': '0x231c2a', '0xf': '0x23293c'}
0x23176a 000e 
0x231a3c 1713 0004 v23=4
0x231a40 0002 0017 
0x231a44 0108 001b 
0x231a48 1059 29de iput WifiStateTracker.mRunState
0x231a4c 1b1d 
0x231a4e 1713 0000 v23=0
0x231a52 0008 001b 
0x231a56 0108 0017 
0x231a5a 206e 3ad6 0010 WifiStateTracker.updateBatteryWorkSourceLocked:VL
0x231a60 1b1e 
0x231a62 0008 001b 
0x231a66 0054 29ea iget WifiStateTracker.mWifiState
0x231a6a 1708 0000 
0x231a6e 0174 a9cb 0017 AtomicInteger.get:I
0x231a74 170a 
0x231a76 1813 0001 v24=1
0x231a7a 0002 0017 
0x231a7e 0102 0018 
0x231a82 1032 00be eq 231bfe
0x231a86 0008 001b 
0x231a8a 0054 29ea iget WifiStateTracker.mWifiState
0x231a8e 1708 0000 
0x231a92 0174 a9cb 0017 AtomicInteger.get:I
0x231a98 170a 
0x231a9a 1738 00b2 eqz 231bfe
0x231a9e 1713 0001 v23=1
0x231aa2 0802 0017 
0x231aa6 0838 00b2 eqz 231c0a
0x231aaa 171a 6ae9 'WifiStateTracker'
0x231aae 181a 5ae1 'Supplicant died unexpectedly'
0x231ab2 0277 5b35 0017 Log.v:ILL
0x231ab8 1714 c369 0000 v23=0xc369
0x231abe 0838 00af eqz 231c1c
0x231ac2 1813 0002 v24=2
0x231ac6 0277 5b11 0017 EventLog.writeEvent:III
0x231acc 0174 3a65 001b WifiStateTracker.closeSupplicantConnection:V
0x231ad2 0838 000b eqz 231ae8
0x231ad6 1713 0001 v23=1
0x231ada 0008 001b 
0x231ade 0102 0017 
0x231ae2 206e 3aa2 0010 WifiStateTracker.resetConnections:VZ
0x231ae8 1b1d 
0x231aea 0008 001b 
0x231aee 0054 29bf iget WifiStateTracker.mDhcpTarget
0x231af2 1708 0000 
0x231af6 1738 0017 eqz 231b24
0x231afa 0008 001b 
0x231afe 0054 29bf iget WifiStateTracker.mDhcpTarget
0x231b02 1708 0000 
0x231b06 0174 3a3e 0017 WifiStateTracker$DhcpHandler.getLooper:L
0x231b0c 170c 
0x231b0e 0174 44b2 0017 Looper.quit:V
0x231b14 1713 0000 v23=0
0x231b18 0008 0017 
0x231b1c 0108 001b 
0x231b20 105b 29bf iput WifiStateTracker.mDhcpTarget
0x231b24 1b1e 
0x231b26 0008 001b 
0x231b2a 0054 29bd iget WifiStateTracker.mContext
0x231b2e 1708 0000 
0x231b32 1822 0211 Intent
0x231b36 191a 748f 'android.net.wifi.STATE_CHANGE'
0x231b3a 0276 14d7 0018 Intent.<init>:VL
0x231b40 0274 139b 0017 Context.removeStickyBroadcast:VL
0x231b46 0071 03fe 0000 ActivityManagerNative.isSystemReady:Z
0x231b4c 170a 
0x231b4e 1738 0024 eqz 231b96
0x231b52 0c22 0211 Intent
0x231b56 171a 7493 'android.net.wifi.supplicant.CONNECTION_CHANGE'
0x231b5a c007 
0x231b5c 0108 0017 
0x231b60 2070 14d7 0010 Intent.<init>:VL
0x231b66 171a 819a 'connected'
0x231b6a 1813 0000 v24=0
0x231b6e c007 
0x231b70 0108 0017 
0x231b74 0202 0018 
0x231b78 306e 1522 0210 Intent.putExtra:LLZ
0x231b7e 0008 001b 
0x231b82 0054 29bd iget WifiStateTracker.mContext
0x231b86 1708 0000 
0x231b8a 0008 0017 
0x231b8e c107 
0x231b90 206e 139d 0010 Context.sendBroadcast:VL
0x231b96 1762 25ab sget NetworkInfo$DetailedState.DISCONNECTED
0x231b9a 0008 001b 
0x231b9e 0108 0017 
0x231ba2 206e 3ab2 0010 WifiStateTracker.setDetailedState:VL
0x231ba8 1762 28e0 sget SupplicantState.UNINITIALIZED
0x231bac 0008 001b 
0x231bb0 0108 0017 
0x231bb4 2070 3abf 0010 WifiStateTracker.setSupplicantState:VL
0x231bba 1713 0000 v23=0
0x231bbe 0002 0017 
0x231bc2 0108 001b 
0x231bc6 105c 29c3 iput WifiStateTracker.mHaveIpAddress
0x231bca 1713 0000 v23=0
0x231bce 0002 0017 
0x231bd2 0108 001b 
0x231bd6 105c 29d8 iput WifiStateTracker.mObtainingIpAddress
0x231bda 0838 fdc8 eqz 23176a
0x231bde 0008 001b 
0x231be2 0054 29e7 iget WifiStateTracker.mWM
0x231be6 1708 0000 
0x231bea 1813 0000 v24=0
0x231bee 0274 39f0 0017 WifiManager.setWifiEnabled:ZZ
0x231bf4 0029 fdbb goto 23176a
0x231bf8 170d 
0x231bfa 1b1e 
0x231bfc 1727 
0x231bfe 1713 0000 v23=0
0x231c02 0802 0017 
0x231c06 0029 ff50 goto 231aa6
0x231c0a 171a 6ae9 'WifiStateTracker'
0x231c0e 181a 1555 'Connection to supplicant lost'
0x231c12 0277 5b35 0017 Log.v:ILL
0x231c18 0029 ff50 goto 231ab8
0x231c1c 1813 0000 v24=0
0x231c20 0029 ff53 goto 231ac6
0x231c24 170d 
0x231c26 1b1e 
0x231c28 1727 
1474f96009e7935d60496ca05615b23cc801d4319a0fa665ff405eedfa7e5d54
0 [0, 1, 1, 1, 1]
1 [0, 0, 0, 0, 0]
2 [0, 1, 1, 1, 1]
3 [0, 1, 1, 1, 1]
4 [0, 1, 1, 1, 1]
~~~
