# SystemClock.elapsedRealtime(): от JNI к /dev/alarm

OEM v1.0, локальные Evidence IDs. Адреса hex в соответствующей ELF-библиотеке, Thumb. См. [команды ядра](rtc-get-time.md).

**RTCAJ1.** В libandroid_runtime.so register_android_os_SystemClock на 5A2A0 передаёт класс android/os/SystemClock и четыре записи от 95A80. В 95A98 метод elapsedRealtime ()J → 5A285, код 5A284 → 2F790, ARM PLT с 2F794 для _ZN7android15elapsedRealtimeEv. В libutils.so этому экспорту соответствует 1E805.

**RTCAJ2.** В 1E804–1E83A при сохранённом fd=−1 запрашивается open("/dev/alarm",0), затем android_atomic_release_cas; при проигрыше закрывается локальный fd. Для ioctl используется заново прочитанное значение. Команда 40086134h — тип 3, то есть [прошедшее время с поправкой](rtc-elapsed.md). При возврате 0 из ioctl пара секунд и наносекунд превращается в (с×10⁹+нс)/10⁶ с целочисленным делением. Это миллисекунды, не прямое чтение микросхемы RTC.

**RTCAJ3.** Любой ненулевой ответ ioctl ведёт на 1E84E → systemTime(1) с последующим делением на миллион. В 1F310–1F33C по индексу 1 передаётся clock_gettime с clockid=1. Такой же источник и делитель у uptimeMillis на 1E7EC. Отдельной ошибки Java этот путь не возвращает. При переходе между источниками разность соседних показаний не обязательно отражает реальный интервал. Наличие ошибки, длительность сна и показания на книге не измерялись.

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
b=fs.read(fs.inode(fs.lookup('lib/libandroid_runtime.so')))
assert sha(b)=='e62ccec1637a22d2435fb0b6c4a3eb06fc53bca59c0877f83c82073b808ae426'
u=lambda j:struct.unpack_from('<I',b,j)[0];z=lambda j:b[j:].split(bytes(1))[0];H=list(range(u(32),len(b)-39,40));sym=next(j for j in H if u(j+4)==11);st=u(H[u(sym+24)]+16)
rel={u(j):z(st+u(u(sym+16)+16*(u(j+4)>>8))) for h in H if u(h+4)==9 for j in range(u(h+16),u(h+16)+u(h+20),8)}
assert z(u(0x5a2b0)+0x5a2aa)==b'android/os/SystemClock'
T=u(0x5a2b4)+0x5a2ac;assert T==0x95a80
assert (z(u(T+24)),z(u(T+28)),u(T+32))==(b'elapsedRealtime',b'()J',0x5a285)
md=c.Cs(c.CS_ARCH_ARM,c.CS_MODE_THUMB)
i=next(md.disasm(b[0x5a284:0x5a288],0x5a284));assert i.op_str=='#0x2f790' and u(0x2f790)==0x46c04778
x=0x2f794;target=rel[x+8+((u(x+4)&255)<<12)+(u(x+8)&4095)];print(target)
b=fs.read(fs.inode(fs.lookup('lib/libutils.so')))
assert sha(b)=='4463306ff67e0201fae19243af8b4a5072850a1e4cc01c7e83c383fc11cddcbf'
u=lambda j:struct.unpack_from('<I',b,j)[0];z=lambda j:b[j:].split(bytes(1))[0];H=list(range(u(32),len(b)-39,40));sym=next(j for j in H if u(j+4)==11);st=u(H[u(sym+24)]+16)
rel={u(j):z(st+u(u(sym+16)+16*(u(j+4)>>8))) for h in H if u(h+4)==9 for j in range(u(h+16),u(h+16)+u(h+20),8)}
assert [u(j+4) for j in range(u(sym+16),u(sym+16)+u(sym+20),16) if z(st+u(j))==target]==[0x1e805]
assert z(0x1e81a+u(0x1e870))==b'/dev/alarm' and u(0x1e860)==0x40086134
assert u(0x1e864)==10**9 and u(0x1e868)==u(0x1e800)==10**6
assert u(0x1f324+u(0x1f344)+4)==1
for l,h in [(0x1e7ec,0x1e7fe),(0x1e804,0x1e85e),(0x1f310,0x1f33e)]:
 for i in c.Cs(c.CS_ARCH_ARM,c.CS_MODE_THUMB).disasm(b[l:h],l):
  t=i.op_str
  if i.mnemonic=='blx' and t.startswith('#'):
   x=int(t[1:],16);t+=' '+str(rel.get(x+8+((u(x+4)&255)<<12)+(u(x+8)&4095)))
  print(hex(i.address),i.mnemonic,t)
PY
~~~
