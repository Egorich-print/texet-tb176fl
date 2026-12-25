# pretest: отдельная передача двух баз в FB1

**PA1.** В pretest (Thumb VA, файл +8000h) BBAC–BC0E использует глобальный блок G=45374h, тот же, что при [настройке окна](pretest-fb1-window.md). На BBC6 запрос C0445611h к [G] с буфером sp+4. По ABI V4L2 ARM32 это VIDIOC_DQBUF, размер 68 байт. При неотрицательном результате A=[sp+38h], то есть слово +34h внутри структуры (объединение m). Указанный перед запросом тип памяти 3 соответствует USERPTR. Это не доказательство природы адреса в конкретном драйвере.

**PA2.** На BBEA [импорт ioctl](pretest-fb1.md) для [G+1Ch] получает команду 5002h и пару A, A+4B000h со стека. При результате не −1 на BC0E идёт C044560Fh (VIDIOC_QBUF) с исходным буфером к [G]. При −1 показанная ветвь обходит BC0E. Нельзя отождествлять A с [G+18h] из предыдущего 4601h: совпадает расстояние 307200 байт, не установлен общий адрес.

**PA3.** В ядре ARM (VA=C0408000+K) fb1_ioctl C059FBC4–FBD4 выбирает C059FC80. После успешного копирования 8 байт C059FCE0/E4 сохраняют оба слова в F+D0h/F+F0h **до** прибавления смещений P+44h/P+48h. На FD28/FD3C суммы уходят в +2Ch/+30h от [ctx+3Ch]. Это те же базы и прибавки, что в [PF2](fb1-format2.md). При ненулевом остатке угла по модулю 360 перед этими записями есть printk, не немедленный выход. Подтверждён отдельный путь 5002h, а не перенос из var+98h/+9Ch. Источник видеопотока, синхронизация показа и фактический запуск не установлены. ID локальные.

~~~bash
python3 -B - <<'PY'
import sys,hashlib,struct,capstone as c
sys.path.insert(0,'tools/kernel-recover');import recover_factory_kernel as rf
with open('research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img','rb') as f:f.seek(0x67e40);b=f.read(0x517828)
assert hashlib.sha256(b).hexdigest()=='8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c'
a=rf.find_kallsyms_array(b);sy=dict(zip(a['addrs'],a['plain']));v=0xc0408000;u=lambda p:struct.unpack_from('<I',b,p-v)[0]
def lit(p):return u(p+8+(u(p)&4095))
assert sy[u(0xc0903a74)]=='fb1_ioctl'
for i in c.Cs(c.CS_ARCH_ARM,0).disasm(b[0x197c80:0x197d78],0xc059fc80):
 a=i.op_str;print(hex(i.address),i.mnemonic,sy.get(int(a[1:],16),a) if i.mnemonic=='bl' else a)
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
u=lambda p:struct.unpack_from('<I',b,p)[0]
assert u(0x3c58)+0xbbba==u(0x3b94)+0xbad0==0x45374
print(hex(u(0x3c50)),hex(u(0x3c54)))
for i in c.Cs(c.CS_ARCH_ARM,c.CS_MODE_THUMB).disasm(b[0x3bac:0x3c12],0xbbac):print(hex(i.address),i.mnemonic,i.op_str)
PY
~~~

~~~text
0xc059fc80 mov r2, sp
0xc059fc84 mov r0, sp
0xc059fc88 bic r3, r2, #0x1fc0
0xc059fc8c bic r3, r3, #0x3f
0xc059fc90 ldr r3, [r3, #8]
0xc059fc94 adds r2, r8, #8
0xc059fc98 sbcslo r2, r2, r3
0xc059fc9c movlo r3, #0
0xc059fca0 cmp r3, #0
0xc059fca4 bne #0xc059fcc0
0xc059fca8 mov r1, r8
0xc059fcac mov r2, #8
0xc059fcb0 bl __copy_from_user
0xc059fcb4 cmp r0, #0
0xc059fcb8 beq #0xc059fcd0
0xc059fcbc b #0xc059fe08
0xc059fcc0 mov r0, sp
0xc059fcc4 mov r1, #8
0xc059fcc8 bl __memzero
0xc059fccc b #0xc059fe08
0xc059fcd0 ldr r2, [sp]
0xc059fcd4 mov r1, #0x168
0xc059fcd8 ldr r3, [sp, #4]
0xc059fcdc ldr r0, [r6, #0xa8]
0xc059fce0 str r2, [r6, #0xd0]
0xc059fce4 str r3, [r6, #0xf0]
0xc059fce8 ldr ip, [r5, #0x44]
0xc059fcec add r2, r2, ip
0xc059fcf0 str r2, [sp]
0xc059fcf4 ldr r2, [r5, #0x48]
0xc059fcf8 add r3, r3, r2
0xc059fcfc str r3, [sp, #4]
0xc059fd00 bl __aeabi_uidivmod
0xc059fd04 cmp r1, #0
0xc059fd08 beq #0xc059fd14
0xc059fd0c ldr r0, [pc, #0x104]
0xc059fd10 bl printk
0xc059fd14 ldr r1, [sp]
0xc059fd18 mov r3, #1
0xc059fd1c ldr r2, [r4, #0x3c]
0xc059fd20 str r1, [r4, #0x6c]
0xc059fd24 ldr r1, [r4, #0x6c]
0xc059fd28 str r1, [r2, #0x2c]
0xc059fd2c ldr r1, [sp, #4]
0xc059fd30 ldr r2, [r4, #0x3c]
0xc059fd34 str r1, [r4, #0x70]
0xc059fd38 ldr r1, [r4, #0x70]
0xc059fd3c str r1, [r2, #0x30]
0xc059fd40 ldr r1, [r4, #0x40]
0xc059fd44 ldr r2, [r4, #0x3c]
0xc059fd48 bic r1, r1, #0x800
0xc059fd4c str r1, [r4, #0x40]
0xc059fd50 ldr r1, [r4, #0x40]
0xc059fd54 str r1, [r4, #0x40]
0xc059fd58 ldr r1, [r4, #0x40]
0xc059fd5c str r1, [r2]
0xc059fd60 strb r3, [r5, #0x81]
0xc059fd64 str r3, [r4, #0xe0]
0xc059fd68 ldr r3, [r4, #0x3c]
0xc059fd6c ldr r2, [r4, #0xe0]
0xc059fd70 str r2, [r3, #0xa0]
0xc059fd74 ldrb r3, [r5, #0x80]
0xc0445611 0xc044560f
0xbbac push {r4, r5, lr}
0xbbae movs r1, #1
0xbbb0 ldr r4, [pc, #0xa4]
0xbbb2 sub sp, #0x64
0xbbb4 adds r0, r1, #2
0xbbb6 add r4, pc
0xbbb8 subs r3, r0, #3
0xbbba str r1, [sp, #8]
0xbbbc str r0, [sp, #0x34]
0xbbbe str r3, [sp, #0x44]
0xbbc0 ldr r0, [r4]
0xbbc2 add r2, sp, #4
0xbbc4 ldr r1, [pc, #0x88]
0xbbc6 blx #0x9c2c
0xbbca cmp r0, #0
0xbbcc bge #0xbbd8
0xbbce ldr r1, [pc, #0x8c]
0xbbd0 ldr r0, [pc, #0x8c]
0xbbd2 add r1, pc
0xbbd4 add r0, pc
0xbbd6 b #0xbc1e
0xbbd8 ldr r5, [sp, #0x38]
0xbbda movw r1, #0x5002
0xbbde ldr r0, [r4, #0x1c]
0xbbe0 add.w r2, r5, #0x4b000
0xbbe4 str r2, [sp, #0x5c]
0xbbe6 add r2, sp, #0x58
0xbbe8 str r5, [sp, #0x58]
0xbbea blx #0x9c2c
0xbbee cmp.w r0, #-1
0xbbf2 mov r5, r0
0xbbf4 bne #0xbc08
0xbbf6 ldr r1, [pc, #0x6c]
0xbbf8 ldr r0, [pc, #0x6c]
0xbbfa add r1, pc
0xbbfc add r0, pc
0xbbfe adds r1, #0x17
0xbc00 bl #0xc4ec
0xbc04 mov r0, r5
0xbc06 b #0xbc4c
0xbc08 ldr r0, [r4]
0xbc0a add r2, sp, #4
0xbc0c ldr r1, [pc, #0x44]
0xbc0e blx #0x9c2c
~~~
