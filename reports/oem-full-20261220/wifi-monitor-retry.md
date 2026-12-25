# WifiMonitor: повторное подключение к службе

**WMR1.** В framework.jar, classes.dex, WifiMonitor$MonitorThread.connectToSupplicant начинает с v0=0. Вызов 22F6AE идёт через WifiStateTracker.connectToSupplicant к WifiNative.connectToSupplicant (2311E2). После false на 22F6BE вычисляется v1=v0+1, но 22F6C4 сравнивает с 3 старое v0. Только после паузы v0 получает v1. Итого четыре попытки, а не три. На успехе возврат немедленный, включая четвёртую попытку.

**WMR2.** Аргумент 5 попадает через access$300 в nap, где 22FE48 умножает его на 1000 перед Thread.sleep. На четырёх отказах запрашиваются три паузы по 5000 мс. Это не полный тайм-аут: каждый [нативный вызов](wifi-supplicant-connect.md) может отдельно ждать ready. Если все четыре раза служба running и каждый раз исчерпываются 150 ожиданий по 100 мс, сумма запрошенных задержек 4×15+3×5=75 секунд. Если running не обнаружен, этих внутренних ожиданий нет. Это расчёт, не длительность на книге.

**WMR3.** После false на 22FA24 поток переходит на 22FAC6, вызывает notifySupplicantLost и выходит. Метод на 232DB0 запрашивает sendEmptyMessage(2), результат не проверяет. При успехе 22FA34 вызывает notifySupplicantConnection, затем WifiNative.waitForEvent. Это подключение к службе, не к точке доступа. Доставка сообщения и дальнейшая реакция обработчика здесь не установлены.

## Повтор по JAR, сверенной с IMG

Последние строки — номер первого успеха либо None → (результат, вызовы, суммарные межпопыточные задержки в мс). OEM не запускается.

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
  if not code or not d.M[idx].startswith(('WifiMonitor','WifiStateTracker.')):continue
  for x,o,r,t in d.ins(code):
   if any(a<=x<=b for a,b in [(0x22f6a0,0x22f6d8),(0x22fa1c,0x22fa3a),(0x22fac6,0x22fad8),(0x22fd94,0x22fd9a),(0x22fe48,0x22fe58),(0x2311e0,0x2311f2),(0x232db0,0x232db8)]):print(d.M[idx],hex(x),r,t)
B=zipfile.ZipFile(jar).read('classes.dex');print(sha(B))
assert struct.unpack_from('<5H',B,0x22f6be)==(0x01d8,0x0100,0x3212,0x2035,8)
assert struct.unpack_from('<2H',B,0x22fe48)==(0x20d2,1000)
def model(first):
 old=0
 while True:
  if old+1==first:return True,old+1,old*5000
  new=old+1
  if old>=3:return False,new,old*5000
  old=new
for k in [1,2,3,4,None]:print(k,model(k))
PY
~~~

~~~text
[b'wifi.interface=wlan0']
framework 4269b0ce9282f32b786caa50fac15e506d47621e5fdf4f355b83cd011b14fde5
WifiMonitor$MonitorThread.connectToSupplicant:Z 0x22f6a0 0012 v0=0
WifiMonitor$MonitorThread.connectToSupplicant:Z 0x22f6a2 3254 2964 iget WifiMonitor$MonitorThread.this$0
WifiMonitor$MonitorThread.connectToSupplicant:Z 0x22f6a6 1071 3a02 0002 WifiMonitor.access$000:LL
WifiMonitor$MonitorThread.connectToSupplicant:Z 0x22f6ac 020c 
WifiMonitor$MonitorThread.connectToSupplicant:Z 0x22f6ae 106e 3a67 0002 WifiStateTracker.connectToSupplicant:Z
WifiMonitor$MonitorThread.connectToSupplicant:Z 0x22f6b4 020a 
WifiMonitor$MonitorThread.connectToSupplicant:Z 0x22f6b6 0238 0004 eqz 22f6be
WifiMonitor$MonitorThread.connectToSupplicant:Z 0x22f6ba 1212 v2=1
WifiMonitor$MonitorThread.connectToSupplicant:Z 0x22f6bc 020f 
WifiMonitor$MonitorThread.connectToSupplicant:Z 0x22f6be 01d8 0100 
WifiMonitor$MonitorThread.connectToSupplicant:Z 0x22f6c2 3212 v2=3
WifiMonitor$MonitorThread.connectToSupplicant:Z 0x22f6c4 2035 0008 ge 22f6d4
WifiMonitor$MonitorThread.connectToSupplicant:Z 0x22f6c8 5212 v2=5
WifiMonitor$MonitorThread.connectToSupplicant:Z 0x22f6ca 1071 3a06 0002 WifiMonitor.access$300:VI
WifiMonitor$MonitorThread.connectToSupplicant:Z 0x22f6d0 1001 
WifiMonitor$MonitorThread.connectToSupplicant:Z 0x22f6d2 e828 goto 22f6a2
WifiMonitor$MonitorThread.connectToSupplicant:Z 0x22f6d4 0212 v2=0
WifiMonitor$MonitorThread.connectToSupplicant:Z 0x22f6d6 1001 
WifiMonitor$MonitorThread.connectToSupplicant:Z 0x22f6d8 f228 goto 22f6bc
WifiMonitor$MonitorThread.run:V 0x22fa1c 1070 39f8 000d WifiMonitor$MonitorThread.connectToSupplicant:Z
WifiMonitor$MonitorThread.run:V 0x22fa22 060a 
WifiMonitor$MonitorThread.run:V 0x22fa24 0638 0051 eqz 22fac6
WifiMonitor$MonitorThread.run:V 0x22fa28 d654 2964 iget WifiMonitor$MonitorThread.this$0
WifiMonitor$MonitorThread.run:V 0x22fa2c 1071 3a02 0006 WifiMonitor.access$000:LL
WifiMonitor$MonitorThread.run:V 0x22fa32 060c 
WifiMonitor$MonitorThread.run:V 0x22fa34 106e 3a92 0006 WifiStateTracker.notifySupplicantConnection:V
WifiMonitor$MonitorThread.run:V 0x22fa3a 0071 3a3c 0000 WifiNative.waitForEvent:L
WifiMonitor$MonitorThread.run:V 0x22fac6 d654 2964 iget WifiMonitor$MonitorThread.this$0
WifiMonitor$MonitorThread.run:V 0x22faca 1071 3a02 0006 WifiMonitor.access$000:LL
WifiMonitor$MonitorThread.run:V 0x22fad0 060c 
WifiMonitor$MonitorThread.run:V 0x22fad2 106e 3a93 0006 WifiStateTracker.notifySupplicantLost:V
WifiMonitor$MonitorThread.run:V 0x22fad8 000e 
WifiMonitor.access$300:VI 0x22fd94 1071 3a0a 0000 WifiMonitor.nap:VI
WifiMonitor.access$300:VI 0x22fd9a 000e 
WifiMonitor.nap:VI 0x22fe48 20d2 03e8 
WifiMonitor.nap:VI 0x22fe4c 0081 
WifiMonitor.nap:VI 0x22fe4e 2071 a76c 0010 Thread.sleep:VJ
WifiMonitor.nap:VI 0x22fe54 000e 
WifiMonitor.nap:VI 0x22fe56 000d 
WifiMonitor.nap:VI 0x22fe58 fe28 goto 22fe54
WifiStateTracker.connectToSupplicant:Z 0x2311e0 011d 
WifiStateTracker.connectToSupplicant:Z 0x2311e2 0071 3a11 0000 WifiNative.connectToSupplicant:Z
WifiStateTracker.connectToSupplicant:Z 0x2311e8 000a 
WifiStateTracker.connectToSupplicant:Z 0x2311ea 011e 
WifiStateTracker.connectToSupplicant:Z 0x2311ec 000f 
WifiStateTracker.connectToSupplicant:Z 0x2311ee 000d 
WifiStateTracker.connectToSupplicant:Z 0x2311f0 011e 
WifiStateTracker.connectToSupplicant:Z 0x2311f2 0027 
WifiStateTracker.notifySupplicantLost:V 0x232db0 2012 v0=2
WifiStateTracker.notifySupplicantLost:V 0x232db2 206e 3aaa 0001 WifiStateTracker.sendEmptyMessage:ZI
WifiStateTracker.notifySupplicantLost:V 0x232db8 000e 
1474f96009e7935d60496ca05615b23cc801d4319a0fa665ff405eedfa7e5d54
1 (True, 1, 0)
2 (True, 2, 5000)
3 (True, 3, 10000)
4 (True, 4, 15000)
None (False, 4, 15000)
~~~
