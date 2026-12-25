# pretest: запрос захвата YU12

**VC1.** В bin/pretest (Thumb VA = файл +8000h) B7FC вызывает open для /dev/video0 с флагами 2, B802 сохраняет результат в G=45374h. Это тот же слот, что в [DQBUF/QBUF](fb1-buffer-submit.md). При отрицательном результате выход, иначе второй open в B81C. Только после обоих успешных открытий достигается установка формата. Импорты сверены в [PT2](pretest-fb1.md). ID локальные.

**VC2.** B834–B854: r2=sp+10h. Слова по +0,+4,+8,+C,+10 равны 1,640,480,32315559h,1. По ARM32 V4L2 это VIDEO_CAPTURE, 640×480, FourCC YU12, FIELD_NONE. Команда C0CC5605h — VIDIOC_S_FMT. Проверяется знак результата; запрошенный формат не доказывает согласованный формат или наличие камеры.

**VC3.** Уточнение к [PF3](fb1-format2.md): YU12 означает раздельные Y, U, V, не NV12. При плотной упаковке без дополнения размеры 307200 + 76800 + 76800 = 460800 байт, начала плоскостей 0, 4B000h, 5DC00h. Два переданных FB1 адреса совпадают с первыми двумя смещениями такой модели, но не различают раздельную и чередующуюся цветность. Раскладка фактически полученного кадра и трактовка контроллером не установлены.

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
b=fs.read(fs.inode(fs.lookup('bin/pretest')));assert sha(b)=='68910a5cf46bd79fe106fad7d68f26849e2fa914e690be39adf0f09d149d96bf'
u=lambda p:struct.unpack_from('<I',b,p)[0]
for p,q in [(0x3904,0xb7f6),(0x3910,0xb81e)]:print(b[u(p)+q-0x8000:][:50].split(bytes(1))[0])
assert u(0x3908)+0xb7fc==0x45374
assert b[0x38f0:0x38f4]==b'YU12' and u(0x38f4)==0xc0cc5605
for i in c.Cs(c.CS_ARCH_ARM,c.CS_MODE_THUMB).disasm(b[0x37e0:0x385e],0xb7e0):print(hex(i.address),i.mnemonic,i.op_str)
PY
~~~

~~~text
b'/dev/video0'
b'/dev/pmem_cam'
0xb7e0 ldr r3, [pc, #0x118]
0xb7e2 movs r1, #2
0xb7e4 ldr r2, [pc, #0x118]
0xb7e6 add r3, pc
0xb7e8 ldr r0, [pc, #0x118]
0xb7ea push.w {r4, r5, r6, r7, r8, sb, lr}
0xb7ee sub sp, #0xe4
0xb7f0 ldr r7, [r3, r2]
0xb7f2 add r0, pc
0xb7f4 ldr r4, [pc, #0x110]
0xb7f6 ldr r3, [r7]
0xb7f8 add r4, pc
0xb7fa str r3, [sp, #0xdc]
0xb7fc blx #0x9fe4
0xb800 cmp r0, #0
0xb802 str r0, [r4]
0xb804 bge #0xb814
0xb806 ldr r0, [pc, #0x104]
0xb808 mov.w sb, #-1
0xb80c add r0, pc
0xb80e bl #0xc4ec
0xb812 b #0xb8dc
0xb814 ldr r0, [pc, #0xf8]
0xb816 movs r1, #2
0xb818 movs r2, #0
0xb81a add r0, pc
0xb81c blx #0x9fe4
0xb820 cmp r0, #0
0xb822 str r0, [r4, #4]
0xb824 bge #0xb834
0xb826 ldr r0, [pc, #0xec]
0xb828 mov.w sb, #-1
0xb82c add r0, pc
0xb82e bl #0xc4ec
0xb832 b #0xb8cc
0xb834 ldr r0, [pc, #0xb8]
0xb836 mov.w r1, #0x280
0xb83a add r2, sp, #0x10
0xb83c str r1, [sp, #0x14]
0xb83e subs r1, #0xa0
0xb840 str r1, [sp, #0x18]
0xb842 str r0, [sp, #0x1c]
0xb844 mov.w r8, #1
0xb848 ldr r0, [r4]
0xb84a ldr r1, [pc, #0xa8]
0xb84c str.w r8, [sp, #0x10]
0xb850 str.w r8, [sp, #0x20]
0xb854 blx #0x9c2c
0xb858 subs.w sb, r0, #0
0xb85c bge #0xb864
~~~
