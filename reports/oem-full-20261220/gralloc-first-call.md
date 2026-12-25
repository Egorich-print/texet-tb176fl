# gralloc: первый вход через +9Ch

OEM v1.0, локальные Evidence IDs. ARM ELF gralloc.rk29board.so, hex, SHA-256 в проверке. Дополнение к [GML1–3](gralloc-mode-latch.md).

**GFI1.** В секции SHT_PROGBITS [723C,7410) с совпадающими VA и файловым смещением начальные LE32[7400]=3, LE32[7404]=3, байт 7408=1. В проверенных SHT_REL нет целей в [7400,740C). Для единицы не требуется отдельная запись из функции: она уже в образе. Это не снимок памяти после конструкторов.

**GFI2.** В fb_device_open 5CC4 загружает r1 из 5E58, 5CD8 прибавляет 5CE0, 5CEC записывает адрес 47DC в поле +9Ch (не +94h и не +98h). На 4808–4824 при ненулевом байте 7408 код обнуляет его, задаёт r0=0 и при обычной проверке стека возвращается на 4840. До проверки аргумента на 4844, чтения режима на 4994 и отправки дело не доходит. При нуле переход к 4844. Это условие по общему адресу библиотеки, а не флаг в каждом экземпляре устройства.

**GFI3.** Модель для 13 запросов до первого входа, без других записей. Например, после запроса 8 исходное состояние (3,8,1) становится (3,8,0) при раннем возврате. Если следующий вызов достигает 4994, он читает 8, после 49B0 остаётся (3,3,0). Сохранён режим, не копия пикселей. Ни первый показ Android, ни прохождение картинки выключения через этот конкретный вход на книге не наблюдались.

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
u=lambda j:struct.unpack_from('<I',b,j)[0]
b=fs.read(fs.inode(fs.lookup('lib/hw/gralloc.rk29board.so')))
assert sha(b)=='523f0e89b4dc7d978b65d20cd265441783aa6a0c66f7da527d5f8c59eded2445'
assert (u(0x5e58)+0x5ce0)&0xffffffff==0x47dc
assert u(0x5420)+0x480c==0x7400
H=range(u(32),len(b)-39,40)
assert any(u(h+4)==1 and u(h+12)==u(h+16)==0x723c and u(h+20)==0x1d4 for h in H)
assert not any(0x7400<=u(i)<0x740c for h in H if u(h+4)==9 for i in range(u(h+16),u(h+16)+u(h+20),8))
assert struct.unpack_from('<IIB',b,0x7400)==(3,3,1)
for l,h in [(0x5cc4,0x5cf8),(0x47dc,0x484c),(0x4994,0x49b8)]:
 for i in c.Cs(c.CS_ARCH_ARM,0).disasm(b[l:h],l):print(hex(i.address),i.mnemonic,i.op_str)
for request in range(13):
 base,pending,flag=struct.unpack_from('<IIB',b,0x7400)
 if request in (0,3,10):base=request
 pending=request
 if flag:flag=0
 assert not flag and pending==request
 consumed,pending=pending,base
 print(request,consumed,pending)
PY
~~~
