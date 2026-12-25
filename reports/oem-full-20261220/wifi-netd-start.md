# netd и RTL8188EU: совместимость команды START

**WNS1 — поиск.** На [ветви 3](wifi-netd-dispatch.md) в /system/bin/netd (VA ELF Thumb) DD64–DD6C передают точное имя START в DC7C. Первый ioctl на DCB6 — 0x8B0D (SIOCGIWPRIV), вместимость 170 записей. При успехе цикл читает возвращённое число записей, шаг 24 байта, strcmp имени с +8, при совпадении берёт первое слово. Исчерпание списка даёт −1 на DCF6.

**WNS2 — результат.** При отрицательном результате поиска DD72 не переходит к DD88: после сообщения возвращается −1 через DD82 и DDCA. Второго ioctl и задержки нет. При найденном неотрицательном номере DDAC отправляет его с нулевыми длиной и флагами, сохраняет результат, запрашивает usleep(400000) и возвращает сохранённое значение. Это не измерение длительности.

**WNS3 — ядро, VA ARM.** Указатель C090C800 → rtw_private_args C07E66FC, число 56 в C090C7F4 согласуется с расстоянием до следующего символа C07E6C3C. Проверены все 56 полей имени. wps_start и mp_start не совпадают с START. Если интерфейс возвращает именно этот список, поиск завершается −1 до отправки START. Это не утверждение об отсутствии иных механизмов запуска или об отказе клиентского Wi-Fi. Фактический ответ интерфейса и выполнение этой ветви на книге не наблюдались.

## Повтор по двум срезам IMG без запуска OEM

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
b=fs.read(fs.inode(fs.lookup('bin/netd')));assert sha(b)=='6e3be20003979f5cc82bd1223e4efa60b7b9dcd4747a62e8336c1376137db87a'
u=lambda p:struct.unpack_from('<I',b,p)[0]
z=lambda p:b[p:b.index(bytes(1),p)]
S=[struct.unpack_from('<10I',b,u(32)+40*i) for i in range(struct.unpack_from('<H',b,48)[0])]
rel={}
for s in S:
 if s[1]!=9:continue
 sym=S[s[6]];st=S[sym[6]][4]
 for k in range(s[4],s[4]+s[5],8):rel[u(k)]=z(st+u(sym[4]+16*(u(k+4)>>8)))
V=0x8000;md=c.Cs(c.CS_ARCH_ARM,c.CS_MODE_THUMB)
target=z(u(0xddf8-V)+0xdd6e-V);assert target==b'START';print(target,u(0xdddc-V))
for x,y in [(0xdc94,0xdcfe),(0xdd64,0xddcc)]:
 for i in md.disasm(b[x-V:y-V],x):
  t=i.op_str
  if i.mnemonic=='blx':
   j=int(t[1:],16);t+=' '+str(rel[j+8+((u(j-V+4)&255)<<12)+(u(j-V+8)&4095)])
  print(hex(i.address),i.mnemonic,t)
import sys,hashlib,struct,capstone as c
sys.path.insert(0,'tools/kernel-recover');import recover_factory_kernel as rf
with open('research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img','rb') as f:f.seek(0x67e40);b=f.read(0x517828)
assert hashlib.sha256(b).hexdigest()=='8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c'
a=rf.find_kallsyms_array(b);sy=dict(zip(a['addrs'],a['plain']));v=0xc0408000;u=lambda p:struct.unpack_from('<I',b,p-v)[0]
def lit(p):return u(p+8+(u(p)&4095))
T=u(0xc090c800);N=u(0xc090c7f4);assert sy[T]=='rtw_private_args' and T+24*N==min(x for x in sy if x>T)
names=[b[x+8-v:x+24-v].split(bytes(1))[0] for x in range(T,T+24*N,24)]
print(hex(T),N,names.count(target),[(j,n) for j,n in enumerate(names) if b'start' in n.lower()]);assert N==56 and target not in names
PY
~~~

~~~text
b'START' 400000
0xdc94 movs r2, #0x10
0xdc96 blx #0x9fec b'strncpy'
0xdc9a adds r1, r4, #4
0xdc9c add.w r4, r4, #0x1000
0xdca0 movs r0, #0xaa
0xdca2 str r1, [sp, #0x14]
0xdca4 add r2, sp, #4
0xdca6 strh.w r0, [sp, #0x18]
0xdcaa movw r1, #0x8b0d
0xdcae ldr r0, [r4, #0x18]
0xdcb0 movs r3, #0
0xdcb2 strh.w r3, [sp, #0x1a]
0xdcb6 blx #0x9e14 b'ioctl'
0xdcba subs r4, r0, #0
0xdcbc bge #0xdcd0
0xdcbe ldr r1, [pc, #0x58]
0xdcc0 movs r0, #6
0xdcc2 ldr r2, [pc, #0x58]
0xdcc4 mov r3, r4
0xdcc6 add r1, pc
0xdcc8 add r2, pc
0xdcca blx #0x9e84 b'__android_log_print'
0xdcce b #0xdcfa
0xdcd0 ldr r4, [sp, #0x14]
0xdcd2 movs r7, #0
0xdcd4 b #0xdcee
0xdcd6 add.w r0, r4, #8
0xdcda mov r1, r6
0xdcdc blx #0xa0ec b'strcmp'
0xdce0 mov r8, r4
0xdce2 adds r4, #0x18
0xdce4 cbnz r0, #0xdcec
0xdce6 ldr.w r4, [r8]
0xdcea b #0xdcfa
0xdcec adds r7, #1
0xdcee ldrh.w ip, [sp, #0x18]
0xdcf2 cmp r7, ip
0xdcf4 blt #0xdcd6
0xdcf6 mov.w r4, #-1
0xdcfa ldr r1, [sp, #0x24]
0xdcfc mov r0, r4
0xdd64 ldr r2, [pc, #0x90]
0xdd66 mov r0, r6
0xdd68 mov r1, r4
0xdd6a add r2, pc
0xdd6c bl #0xdc7c
0xdd70 subs r7, r0, #0
0xdd72 bge #0xdd88
0xdd74 ldr r1, [pc, #0x84]
0xdd76 movs r0, #6
0xdd78 ldr r2, [pc, #0x84]
0xdd7a add r1, pc
0xdd7c add r2, pc
0xdd7e blx #0x9e84 b'__android_log_print'
0xdd82 mov.w r4, #-1
0xdd86 b #0xddc8
0xdd88 mov r1, r4
0xdd8a movs r2, #0x10
0xdd8c add r0, sp, #4
0xdd8e blx #0x9fec b'strncpy'
0xdd92 adds r0, r6, #4
0xdd94 add.w r6, r6, #0x1000
0xdd98 add r2, sp, #4
0xdd9a movs r1, #0
0xdd9c str r0, [sp, #0x14]
0xdd9e strh.w r1, [sp, #0x18]
0xdda2 mov r1, r7
0xdda4 ldr r0, [r6, #0x18]
0xdda6 movs r3, #0
0xdda8 strh.w r3, [sp, #0x1a]
0xddac blx #0x9e14 b'ioctl'
0xddb0 mov r4, r0
0xddb2 ldr r0, [pc, #0x28]
0xddb4 blx #0x9d98 b'usleep'
0xddb8 ldr r1, [pc, #0x48]
0xddba ldr r2, [pc, #0x4c]
0xddbc movs r0, #3
0xddbe add r1, pc
0xddc0 mov r3, r4
0xddc2 add r2, pc
0xddc4 blx #0x9e84 b'__android_log_print'
0xddc8 ldr r2, [sp, #0x24]
0xddca mov r0, r4
0xc07e66fc 56 0 [(6, b'wps_start'), (27, b'mp_start')]
~~~
