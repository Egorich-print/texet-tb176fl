# pretest: как передаются смещения FB1

**PW1.** После [5001h](fb1-query-size.md) утилита запрашивает 4600h в BAD0. При результате не −1 меняет поля полученной структуры и вызывает 4601h в BB48. Адреса Thumb VA, файловое смещение = VA − 8000h. Виртуальная область 640×480 (+08/+0C), bpp=16 (+18). Активные размеры w,h по +00/+04 — минимумы соответствующих размеров. По +10/+14 записаны xoffset и yoffset внутри виртуальной области. По +98/+9C идут слово из глобального блока +18 и то же значение плюс 4B000h (307200, ровно 640×480). Это не доказательство конкретного формата данных.

**PW2.** +1C = (w << 8) | (h << 20); +50 = 2 | (x << 8) | (y << 20), где x,y — отступы относительно экрана. В обоих случаях младшая координата маскируется 000FFF00h после сдвига. Ядро fb1_check_var (VA C059DA88/DA8C и DAC4/DBA8) читает эти слова и извлекает биты 19:8. Стандартные смещения читает отдельно на C059DBD8/DBF4. ID локальные.

| Экран | Активная область | xoffset,yoffset | x,y | +1C | +50 |
|---|---|---|---|---|---|
|800×600|640×480|0,0|80,60|1E028000|03C05002|
|600×800|600×480|20,0|0,160|1E025800|0A000002|

Для второго случая 20 — пропуск слева внутри исходных 640 столбцов, а не сдвиг окна вправо. Описан запрос до коррекции ядром. Принятие параметров, запуск программы и вывод на стекло не подтверждены.

~~~bash
python3 -B - <<'PY'
import sys,hashlib,struct,capstone as c
sys.path.insert(0,'tools/kernel-recover');import recover_factory_kernel as rf
with open('research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img','rb') as f:f.seek(0x67e40);b=f.read(0x517828)
assert hashlib.sha256(b).hexdigest()=='8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c'
a=rf.find_kallsyms_array(b);sy=dict(zip(a['addrs'],a['plain']));v=0xc0408000;u=lambda p:struct.unpack_from('<I',b,p-v)[0]
def lit(p):return u(p+8+(u(p)&4095))
for i in c.Cs(c.CS_ARCH_ARM,0).disasm(b[0x195a70:0x195c20],0xc059da70):
 if i.mnemonic=='ubfx' or 'lsr' in i.mnemonic or any(x in i.op_str for x in ('[r4, #0x50]', '[r4, #0x1c]', '[r4, #0x10]', '[r4, #0x14]')):print(hex(i.address),i.mnemonic,i.op_str)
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
assert struct.unpack_from('<I',b,0x3b78)[0]==0xfff00
for i in c.Cs(c.CS_ARCH_ARM,c.CS_MODE_THUMB).disasm(b[0x3ac4:0x3b54],0xbac4):print(hex(i.address),i.mnemonic,i.op_str)
for W,H in [(800,600),(600,800)]:
 w,h=min(W,640),min(H,480);x,y=(W-w)//2,(H-h)//2
 print(W,H,w,h,(640-w)//2,(480-h)//2,hex(w<<8|h<<20),hex(2|x<<8|y<<20))
PY
~~~

~~~text
0xc059da88 ldr sb, [r4, #0x50]
0xc059da8c ldr r5, [r4, #0x1c]
0xc059dac4 ubfx r0, r5, #8, #0xc
0xc059dae4 lsr r3, r5, #0x14
0xc059dba8 ubfx r0, sb, #8, #0xc
0xc059dbc0 lsr r2, sb, #0x14
0xc059dbd8 ldr r2, [r4, #0x10]
0xc059dbf4 ldr r2, [r4, #0x14]
0xbac4 ldr r4, [pc, #0xcc]
0xbac6 mov.w r1, #0x4600
0xbaca mov r2, sp
0xbacc add r4, pc
0xbace ldr r0, [r4, #0x1c]
0xbad0 blx #0x9c2c
0xbad4 cmp.w r0, #-1
0xbad8 bne #0xbaf8
0xbada ldr r1, [pc, #0xbc]
0xbadc ldr r0, [pc, #0xbc]
0xbade add r1, pc
0xbae0 add r0, pc
0xbae2 ldr r5, [pc, #0xbc]
0xbae4 adds r1, #0xc
0xbae6 bl #0xc4ec
0xbaea mov.w r4, #-1
0xbaee add r5, pc
0xbaf0 ldr r0, [r5, #0x1c]
0xbaf2 cmp r0, #0
0xbaf4 ble #0xbb6e
0xbaf6 b #0xbb64
0xbaf8 ldr r0, [pc, #0x7c]
0xbafa lsls r7, r7, #8
0xbafc mov.w r1, #0x280
0xbb00 lsl.w sl, sl, #0x14
0xbb04 and.w r3, r7, r0
0xbb08 str r1, [sp, #8]
0xbb0a adds r2, r3, #2
0xbb0c subs r1, #0xa0
0xbb0e str r1, [sp, #0xc]
0xbb10 add.w r1, r2, sl
0xbb14 str r1, [sp, #0x50]
0xbb16 movs r2, #0x10
0xbb18 ldr r1, [r4, #0x18]
0xbb1a ldr r0, [pc, #0x5c]
0xbb1c stm.w sp, {r5, r6}
0xbb20 lsls r5, r5, #8
0xbb22 and.w ip, r5, r0
0xbb26 lsls r6, r6, #0x14
0xbb28 add.w r0, r1, #0x4b000
0xbb2c str r2, [sp, #0x18]
0xbb2e str r1, [sp, #0x98]
0xbb30 mov r2, sp
0xbb32 str r0, [sp, #0x9c]
0xbb34 movw r1, #0x4601
0xbb38 ldr r0, [r4, #0x1c]
0xbb3a add.w r3, r6, ip
0xbb3e str.w sb, [sp, #0x10]
0xbb42 str.w r8, [sp, #0x14]
0xbb46 str r3, [sp, #0x1c]
0xbb48 blx #0x9c2c
0xbb4c cmp.w r0, #-1
0xbb50 mov r4, r0
0xbb52 bne #0xbb6c
800 600 640 480 0 0 0x1e028000 0x3c05002
600 800 600 480 20 0 0x1e025800 0xa000002
~~~
