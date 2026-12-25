# FB1: вызов open в заводском pretest

**PT1.** В разделе system точный ASCII-путь /dev/graphics/fb1 найден в bin/pretest по файловому смещению 3251D. Поиск охватывает обычные файлы ext3 и верхний уровень APK/JAR. В gralloc.rk29board.so и overlay.rk29sdk.so есть шаблоны с %u. В первом на ARM 552C перед форматированием 5534 передаётся номер 0, после ошибки открытия 5550 возвращается к следующему шаблону. Номер для overlay здесь не установлен. Сборка строк, другие кодировки и разделы не исключены.

**PT2.** В pretest (Thumb, VA = смещение +8000h) BA34 и BA40 формируют адрес 3A51Dh. BA42 вызывает open(path,2,0), то есть запрашивает чтение и запись. Результат сохраняется на BA4C. При отрицательном результате ветвь BA50–BA62 устанавливает −1 в r4 и обходит запрос. При неотрицательном BA64–BA6A вызывает ioctl(fd,5001h,sp+A0h). Проверены обе релокации. Адреса и ID локальные.

**PT3.** Это конкретный программный путь к [открытию FB1](fb1-open-rotate.md), не доказательство запуска pretest при старте Android, успешного открытия узла или отказа WIN0. Значение команды 5001h не выводится только из номера. Программу не запускали.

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
def check(n,b):
 for m in re.finditer(rb'/dev/(?:graphics/)?fb[0-9%a-z]*',b):print(n,hex(m.start()),m.group())
def walk(p,i):
 for n,j,t in fs.listdir(i):
  if n in ('.','..'):continue
  q=p+'/'+n
  if t==2:walk(q,j)
  elif t==1:
   b=fs.read(fs.inode(j));check(q,b)
   if n.endswith(('.apk','.jar')):
    with zipfile.ZipFile(io.BytesIO(b)) as z:
     for m in z.infolist():check(q+'!'+m.filename,z.read(m))
walk('',2)
b=fs.read(fs.inode(fs.lookup('bin/pretest')));assert sha(b)=='68910a5cf46bd79fe106fad7d68f26849e2fa914e690be39adf0f09d149d96bf'
u=lambda p:struct.unpack_from('<I',b,p)[0]
z=lambda p:b[p:b.index(bytes(1),p)]
S=[struct.unpack_from('<10I',b,u(32)+40*i) for i in range(struct.unpack_from('<H',b,48)[0])]
rel={}
for s in S:
 if s[1]!=9:continue
 sym=S[s[6]];st=S[sym[6]][4]
 for k in range(s[4],s[4]+s[5],8):rel[u(k)]=z(st+u(sym[4]+16*(u(k+4)>>8)))
assert z(u(0x3b7c)+0x3a44)==b'/dev/graphics/fb1'
for x in [0x9fe4,0x9c2c]:
 p=x-0x8000;g=x+8+((u(p+4)&255)<<12)+(u(p+8)&4095);print(hex(x),hex(g),rel[g])
for i in c.Cs(c.CS_ARCH_ARM,c.CS_MODE_THUMB).disasm(b[0x3a34:0x3a70],0xba34):print(hex(i.address),i.mnemonic,i.op_str)
PY
~~~

~~~text
/lib/libsurfaceflinger.so 0x29caa b'/dev/graphics/fb0'
/lib/hw/gralloc.rk29board.so 0x6c84 b'/dev/graphics/fb%u'
/lib/hw/gralloc.rk29board.so 0x6c98 b'/dev/fb%u'
/lib/hw/copybit.rk29board.so 0x2981 b'/dev/graphics/fb0'
/lib/hw/epd.rk29board.so 0x828 b'/dev/graphics/fb0'
/lib/hw/overlay.rk29sdk.so 0x2ed7 b'/dev/graphics/fb%u'
/lib/hw/overlay.rk29sdk.so 0x2eea b'/dev/fb%u'
/lib/egl/libGLES_android.so 0x17e13 b'/dev/graphics/fb0'
/lib/libui.so 0x30955 b'/dev/graphics/fb0'
/lib/libandroid_runtime.so 0x8b60f b'/dev/graphics/fb0'
/bin/busybox 0x1a3a09 b'/dev/fb0'
/bin/pretest 0x3251d b'/dev/graphics/fb1'
/bin/pretest 0x3283e b'/dev/graphics/fb0'
/app/orion_viewer_0.52.2_armeabi_v7a_20140219_signal.apk!classes.dex 0xf703b b'/dev/graphics/fb'
0x9fe4 0x44420 b'open'
0x9c2c 0x442ec b'ioctl'
0xba34 ldr r0, [pc, #0x144]
0xba36 movs r1, #2
0xba38 push.w {r4, r5, r6, r7, r8, sb, sl, lr}
0xba3c movs r2, #0
0xba3e sub sp, #0xa8
0xba40 add r0, pc
0xba42 blx #0x9fe4
0xba46 ldr r3, [pc, #0x138]
0xba48 add r3, pc
0xba4a cmp r0, #0
0xba4c str r0, [r3, #0x1c]
0xba4e bge #0xba64
0xba50 ldr r1, [pc, #0x130]
0xba52 mov.w r4, #-1
0xba56 ldr r0, [pc, #0x130]
0xba58 add r1, pc
0xba5a add r0, pc
0xba5c adds r1, #0xc
0xba5e bl #0xc4ec
0xba62 b #0xbb6e
0xba64 movw r1, #0x5001
0xba68 add r2, sp, #0xa0
0xba6a blx #0x9c2c
0xba6e cmp r0, #0
~~~
