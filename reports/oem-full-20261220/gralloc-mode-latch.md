# gralloc: запрос 8 и восстановление базового режима

OEM v1.0, локальные Evidence IDs. Адреса hex в gralloc.rk29board.so ARM; SHA-256 в проверке. Продолжение [SFP3](shutdown-paint.md).

**GML1.** В fb_device_open на 5CD4/5CE4 вычисляется (LE32[5E60]+5CEC) mod 2³² = 3388, на 5CF4 запись в +98h. Обработчик 3388–33BC для 0,3,10 пишет r1 в ELF VA 7400h, затем для всех значений пишет r1 в 7404h и возвращает 0. Ни ioctl, ни копирования пикселей. Имена «базовый» и «запрошенный» описывают роль слов, не символы ELF.

**GML2.** В 4958–495C sl=7400h. На 4994 LDM берёт базовый режим в r3 и запрошенный в r7. Сравнения 49A4–49A8 выделяют 1 и 8. На 49B0 безусловно восстанавливается [7404h]=r3 до перехода на 4CAC. Поэтому 8 при таком чтении расходуется до подтверждения отправки. Более ранняя ветвь 4808–4824 проверяет другой байт 7408h и может обойти чтение. Не каждый вход равнозначен потреблению запроса. См. также [порог счётчика](gralloc-mode8-wake.md).

**GML3.** Модель двух последовательных запросов до одного чтения, без сторонних записей: 3×13×13=507 сочетаний. При базе 3 два запроса 8 дают один считанный 8 и восстановленный 3. Запросы 8,1 дают 1 и восстановленный 3. Запросы 10,8 дают 8 и восстановленный 10. Модель не симулирует дальнейшие ветви, конкуренцию потоков или фактический показ. Слово режима не является очередью кадров EBC.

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
assert (u(0x5e60)+0x5cec)&0xffffffff==0x3388
assert u(0x33c0)+0x33ac==u(0x33c4)+0x33bc==u(0x5438)+0x4964==0x7400
for l,h in [(0x5cd4,0x5cf8),(0x3388,0x33c0),(0x4958,0x49b8),(0x47f8,0x4828)]:
 for i in c.Cs(c.CS_ARCH_ARM,0).disasm(b[l:h],l):print(hex(i.address),i.mnemonic,i.op_str)
N=0
for base in (0,3,10):
 for x in range(13):
  for y in range(13):
   a=base
   for m in (x,y):
    if m in (0,3,10):a=m
    pending=m
   first=pending;pending=a
   assert first==y and pending==next(v for v in (y,x,base) if v in (0,3,10))
   N+=1
print(N)
PY
~~~
