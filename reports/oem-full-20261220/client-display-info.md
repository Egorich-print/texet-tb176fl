# SurfaceComposerClient::getDisplayInfo → JNI

**CI1.** В libsurfaceflinger_client.so заводского system метод 169CC (86 байт, Thumb, VA ELF) сравнивает номер с 3 без знака. Вне 0…3, включая отрицательные, возвращает −22 до заполнения. Внутри диапазона 16950 возвращает B из поля +8 объекта, полученного на 16952. Начало записи R=B+32×(id+1). Проверки бита наличия дисплея в самом методе нет. Это не доказательство четырёх подключённых дисплеев. ID локальные.

**CI2.** Полуслова R+0/+2 расширяются до слов DisplayInfo+0/+4. Байт R+5 идёт на +28h. Четыре слова переносятся без арифметики, в том числе без перестановки DPI по ориентации:

| R (hex) | DisplayInfo (hex) | [JNI](display-jni-density.md) |
|---|---|---|
| 08 | 2C | mRefreshRate |
| 0C | 30 | mDensity |
| 10 | 34 | mDpiX |
| 14 | 38 | mDpiY |

**CI3.** После записей 16A12–16A18 передаёт байт R+4 и DisplayInfo+8 хвостовым переходом в getPixelFormatInfo (Thumb 107EC → ARM 107F0 → GOT 1B718). Его результат становится результатом метода. При отрицательном статусе [JD3](display-jni-density.md) пропускает перенос метрик в Java, несмотря на уже заполненные поля. Это условная ветвь, не наблюдение сбоя. Кто записывает R в серверном процессе и какие значения были при запуске, здесь не установлено.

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
import struct,capstone as c
b=fs.read(fs.inode(fs.lookup('lib/libsurfaceflinger_client.so')))
assert sha(b)=='3886bab94369e84b02cb3f27a025b7fffadfdc4857655832becaf8eacb4d5e93'
u=lambda p:struct.unpack_from('<I',b,p)[0]
z=lambda p:b[p:b.index(bytes(1),p)]
S=[struct.unpack_from('<10I',b,u(32)+40*i) for i in range(struct.unpack_from('<H',b,48)[0])]
rel={}
for s in S:
 if s[1]!=9:continue
 sym=S[s[6]];st=S[sym[6]][4]
 for k in range(s[4],s[4]+s[5],8):rel[u(k)]=z(st+u(sym[4]+16*(u(k+4)>>8)))
x=0x107f0;g=x+8+((u(x+4)&255)<<12)+(u(x+8)&4095)
assert b[0x107ec:x].hex()=='7847c046' and b'getPixelFormatInfo' in rel[g]
print(hex(g),rel[g])
for a,e in [(0x16950,0x1695a),(0x169cc,0x16a22)]:
 for i in c.Cs(c.CS_ARCH_ARM,c.CS_MODE_THUMB).disasm(b[a:e],a):print(hex(i.address),i.mnemonic,i.op_str)
PY
~~~

~~~text
0x1b718 b'_ZN7android18getPixelFormatInfoEiPNS_15PixelFormatInfoE'
0x16950 push {r3, lr}
0x16952 bl #0x16914
0x16956 ldr r0, [r0, #8]
0x16958 pop {r3, pc}
0x169cc cmp r0, #3
0x169ce push {r4, r5, r6, lr}
0x169d0 mov r4, r0
0x169d2 mov r5, r1
0x169d4 bhi #0x16a1c
0x169d6 bl #0x16950
0x169da adds r3, r4, #1
0x169dc lsls r4, r4, #5
0x169de lsls r2, r3, #5
0x169e0 ldrh r1, [r0, r2]
0x169e2 adds r3, r0, r2
0x169e4 adds r4, r0, r4
0x169e6 uxth r2, r1
0x169e8 str r2, [r5]
0x169ea ldrh.w ip, [r3, #2]
0x169ee uxth.w r1, ip
0x169f2 str r1, [r5, #4]
0x169f4 ldrb r2, [r3, #5]
0x169f6 strb.w r2, [r5, #0x28]
0x169fa ldr.w ip, [r4, #0x30]
0x169fe str.w ip, [r5, #0x34]
0x16a02 ldr r0, [r4, #0x34]
0x16a04 str r0, [r5, #0x38]
0x16a06 ldr r1, [r4, #0x28]
0x16a08 str r1, [r5, #0x2c]
0x16a0a add.w r1, r5, #8
0x16a0e ldr r2, [r4, #0x2c]
0x16a10 str r2, [r5, #0x30]
0x16a12 ldrb r0, [r3, #4]
0x16a14 pop.w {r4, r5, r6, lr}
0x16a18 b.w #0x107ec
0x16a1c mvn r0, #0x15
0x16a20 pop {r4, r5, r6, pc}
~~~
