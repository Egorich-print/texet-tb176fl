# FB1: команда 5001h и расчёт размеров pretest

**PQ1.** В [таблице FB1](fb-set-par.md) C0903A30+44h → fb1_ioctl C059FBAC. Для 5002h−1 переход C059FBE8 → C059FC08. Читается F+A8h (var.rotate) именно этого framebuffer. При 90 или 270 сначала берётся полуслово ctx+2BAh, затем ctx+2B8h. Иначе порядок прямой. Два расширенных до 32 бит слова копируются пользователю за один вызов на C059FC70 (8 байт). Это размеры из [встроенного профиля](fb-screen-profile.md), не виртуальная высота, не шаг строки и не угол из свойства Android. VA ARM ядра, база C0408000. ID локальные.

**PQ2.** После [открытия FB1](pretest-fb1.md) утилита при неотрицательном результате читает слова sp+A0h и sp+A4h. В Thumb BA7C–BAC2 (ELF VA, база 8000h) для каждой оси вычисляются минимум с 640 или 480 и половина положительной разности с округлением вниз. Смещение для большей стороны хранится отдельно: r7/sl при превышении экрана над эталоном, sb/r8 в обратном случае.

| Угол FB1 | Ответ для профиля 800×600 | Минимумы | r7, sl | sb, r8 |
|---|---|---|---|---|
| 0, 180 | 800×600 | 640×480 | 80, 60 | 0, 0 |
| 90, 270 | 600×800 | 600×480 | 0, 160 | 20, 0 |

Расчёт согласуется с центрированием и обрезкой. Он не подтверждает запуск утилиты, конкретный угол, направление копирования или показ на панели. В выводе модели: угол, два размера, два минимума, четыре смещения.

~~~bash
python3 -B - <<'PY'
import sys,hashlib,struct,capstone as c
sys.path.insert(0,'tools/kernel-recover');import recover_factory_kernel as rf
with open('research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img','rb') as f:f.seek(0x67e40);b=f.read(0x517828)
assert hashlib.sha256(b).hexdigest()=='8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c'
a=rf.find_kallsyms_array(b);sy=dict(zip(a['addrs'],a['plain']));v=0xc0408000;u=lambda p:struct.unpack_from('<I',b,p-v)[0]
def lit(p):return u(p+8+(u(p)&4095))
assert sy[u(0xc0903a74)]=='fb1_ioctl'
for x,y in [(0xc059fbac,0xc059fc80),(0xc059fe08,0xc059fe1c)]:
 for i in c.Cs(c.CS_ARCH_ARM,0).disasm(b[x-v:y-v],x):
  a=i.op_str;print(hex(i.address),i.mnemonic,sy.get(int(a[1:],16),a) if a.startswith('#0x') else a)
import sys,io,hashlib
from unittest.mock import patch
from pathlib import Path
sys.path[:0]=['tools/kernel-recover','scratch/oem-full-20261220/libindex'];from ext3 import Ext3
with open('research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img','rb') as f:f.seek(0x1053e40);s=f.read(145369088)
sha=lambda x:hashlib.sha256(x).hexdigest()
assert sha(s)=='d1b4fe25be2f530f58195d8a346c4e6cfc3333e749b5f30a9911f5bac5a64aa2'
with patch('builtins.open',return_value=io.BytesIO(s)):fs=Ext3('system')
import struct,capstone as c,re,zipfile
b=fs.read(fs.inode(fs.lookup('bin/pretest')));assert sha(b)=='68910a5cf46bd79fe106fad7d68f26849e2fa914e690be39adf0f09d149d96bf'
for i in c.Cs(c.CS_ARCH_ARM,c.CS_MODE_THUMB).disasm(b[0x3a64:0x3ac4],0xba64):print(hex(i.address),i.mnemonic,i.op_str)
for a in (0,90,180,270):
 w,h=(600,800) if a in (90,270) else (800,600)
 print(a,w,h,min(w,640),min(h,480),max(w-640,0)//2,max(h-480,0)//2,max(640-w,0)//2,max(480-h,0)//2)
PY
~~~

~~~text
0xc059fbac push {r0, r1, r4, r5, r6, r7, r8, lr}
0xc059fbb0 mov r6, r0
0xc059fbb4 ldr r0, [r0, #0x220]
0xc059fbb8 mov r7, r1
0xc059fbbc mov r8, r2
0xc059fbc0 bl dev_get_drvdata
0xc059fbc4 movw r3, #0x5002
0xc059fbc8 ldr r5, [r6, #0x240]
0xc059fbcc cmp r7, r3
0xc059fbd0 mov r4, r0
0xc059fbd4 beq #0xc059fc80
0xc059fbd8 bhi #0xc059fbec
0xc059fbdc sub r3, r3, #1
0xc059fbe0 cmp r7, r3
0xc059fbe4 bne #0xc059fe10
0xc059fbe8 b #0xc059fc08
0xc059fbec movw r3, #0x5003
0xc059fbf0 cmp r7, r3
0xc059fbf4 beq #0xc059fdb8
0xc059fbf8 add r3, r3, #0x15
0xc059fbfc cmp r7, r3
0xc059fc00 bne #0xc059fe10
0xc059fc04 b #0xc059fdc4
0xc059fc08 ldr r3, [r6, #0xa8]
0xc059fc0c movw r2, #0x10e
0xc059fc10 cmp r3, r2
0xc059fc14 cmpne r3, #0x5a
0xc059fc18 mov r2, sp
0xc059fc1c movweq r3, #0x2ba
0xc059fc20 movne r3, #0x2b8
0xc059fc24 ldrheq r3, [r0, r3]
0xc059fc28 ldrhne r3, [r0, r3]
0xc059fc2c streq r3, [sp]
0xc059fc30 moveq r3, #0x2b8
0xc059fc34 strne r3, [sp]
0xc059fc38 movwne r3, #0x2ba
0xc059fc3c ldrh r3, [r0, r3]
0xc059fc40 str r3, [sp, #4]
0xc059fc44 bic r3, r2, #0x1fc0
0xc059fc48 bic r3, r3, #0x3f
0xc059fc4c ldr r3, [r3, #8]
0xc059fc50 adds r2, r8, #8
0xc059fc54 sbcslo r2, r2, r3
0xc059fc58 movlo r3, #0
0xc059fc5c cmp r3, #0
0xc059fc60 bne #0xc059fe08
0xc059fc64 mov r0, r8
0xc059fc68 mov r1, sp
0xc059fc6c mov r2, #8
0xc059fc70 bl __copy_to_user
0xc059fc74 cmp r0, #0
0xc059fc78 beq #0xc059fe10
0xc059fc7c b #0xc059fe08
0xc059fe08 mvn r0, #0xd
0xc059fe0c b #0xc059fe14
0xc059fe10 mov r0, #0
0xc059fe14 pop {r2, r3, r4, r5, r6, r7, r8, pc}
0xc059fe18 addgt r8, r7, sl, lsr #30
0xba64 movw r1, #0x5001
0xba68 add r2, sp, #0xa0
0xba6a blx #0x9c2c
0xba6e cmp r0, #0
0xba70 bge #0xba7c
0xba72 ldr r1, [pc, #0x118]
0xba74 ldr r0, [pc, #0x118]
0xba76 add r1, pc
0xba78 add r0, pc
0xba7a b #0xbae2
0xba7c ldr r5, [sp, #0xa0]
0xba7e cmp.w r5, #0x280
0xba82 bls #0xba94
0xba84 sub.w r5, r5, #0x280
0xba88 mov.w sb, #0
0xba8c lsrs r7, r5, #1
0xba8e mov.w r5, #0x280
0xba92 b #0xba9e
0xba94 rsb.w sb, r5, #0x280
0xba98 movs r7, #0
0xba9a lsr.w sb, sb, #1
0xba9e ldr r6, [sp, #0xa4]
0xbaa0 cmp.w r6, #0x1e0
0xbaa4 bls #0xbab8
0xbaa6 sub.w r6, r6, #0x1e0
0xbaaa mov.w r8, #0
0xbaae lsr.w sl, r6, #1
0xbab2 mov.w r6, #0x1e0
0xbab6 b #0xbac4
0xbab8 rsb.w r8, r6, #0x1e0
0xbabc mov.w sl, #0
0xbac0 lsr.w r8, r8, #1
0 800 600 640 480 80 60 0 0
90 600 800 600 480 0 160 20 0
180 800 600 640 480 80 60 0 0
270 600 800 600 480 0 160 20 0
~~~
